// Captures golden frames and compiled timelines from the browser prototype.
//
//   node capture.mjs            write tests/golden/prototype/**
//   node capture.mjs --verify   re-capture in memory and fail if anything differs
//
// Uses the system Chromium (set CHROMIUM=/path/to/chrome to override).
// Runs fully offline: fonts come from reference/fonts.js (built by
// tools/fonts/build.py) and every network request is blocked, so the output
// depends only on files in this repo.

import { chromium } from 'playwright-core';
import { readFile, writeFile, mkdir, readdir, rm } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { join, dirname, basename } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const PROTOTYPE = join(ROOT, 'reference', 'yush-prototype.html');
const SCRIPTS = join(ROOT, 'tests', 'scripts');
const OUT = join(ROOT, 'tests', 'golden', 'prototype');
const W = 1080, H = 1920;
// Frames per script: t = 0 plus 8 evenly spaced times up to the end.
const SAMPLES = 8;
// One frame with the paper grain on (and text off), to check the grain overlay.
const GRAIN_FRAME = { script: 'hackathon', t: 9 };
const VERIFY = process.argv.includes('--verify');

function timesFor(duration) {
  const ts = [0];
  for (let k = 1; k <= SAMPLES; k++) ts.push(Math.round((duration * k / SAMPLES) * 1000) / 1000);
  return ts;
}
const frameName = t => `t${t.toFixed(3).padStart(6, '0')}.png`;

async function openPrototype(browser) {
  const ctx = await browser.newContext({ viewport: { width: 1400, height: 2300 }, deviceScaleFactor: 1 });
  await ctx.route('**/*', async route => {
    const url = route.request().url();
    if (url.startsWith('file://')) return route.continue();
    return route.abort();
  });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  await page.goto(pathToFileURL(PROTOTYPE).href);
  // Make the stage exactly 1080 CSS px wide so the canvas is 1080x1920 at scale 1.
  await page.addStyleTag({ content: '.col{width:1080px!important;max-width:none!important}.app{max-width:none!important;display:block!important}' });
  await page.waitForFunction(() => window.__yush, null, { timeout: 10000 });
  await page.evaluate(() => window.__yush.ready);
  await page.waitForFunction(([w, h]) => {
    const c = document.getElementById('cv');
    return c.width === w && c.height === h;
  }, [W, H], { timeout: 10000 });
  const fontsOk = await page.evaluate(() => document.fonts.check('100px Anek100') && document.fonts.check('100px Anek75'));
  if (!fontsOk) throw new Error('Anek fonts did not load; run tools/fonts/build.py to rebuild reference/fonts.js');
  if (errors.length) throw new Error('prototype page errors:\n' + errors.join('\n'));
  return { page, ctx };
}

async function captureScript(page, name, src) {
  const duration = await page.evaluate(s => { window.__yush.load(s); return window.__yush.TL.TOT; }, src);
  const timeline = await page.evaluate(() => JSON.stringify(window.__yush.TL, null, 1));
  const times = timesFor(duration);
  const frames = [];
  for (const t of times) {
    const shot = async opts => {
      const dataUrl = await page.evaluate(([t, opts]) => {
        window.__yush.set(opts);
        window.__yush.seek(t);
        const half = document.createElement('canvas');
        half.width = 540; half.height = 960;
        const g = half.getContext('2d');
        g.imageSmoothingQuality = 'high';
        g.drawImage(document.getElementById('cv'), 0, 0, 540, 960);
        return half.toDataURL('image/png');
      }, [t, opts]);
      return Buffer.from(dataUrl.split(',')[1], 'base64');
    };
    // Grain is off in goldens: it is a fixed overlay checked once (GRAIN_FRAME),
    // and leaving it in makes every PNG nearly incompressible.
    frames.push({
      t,
      full: `${name}/full/${frameName(t)}`,
      fullPng: await shot({ text: true, grain: false }),
      scene: `${name}/scene/${frameName(t)}`,
      scenePng: await shot({ text: false, grain: false }),
    });
  }
  let grain = null;
  if (name === GRAIN_FRAME.script) {
    const t = GRAIN_FRAME.t;
    const dataUrl = await page.evaluate(t => {
      window.__yush.set({ text: false, grain: true });
      window.__yush.seek(t);
      const half = document.createElement('canvas');
        half.width = 540; half.height = 960;
        const g = half.getContext('2d');
        g.imageSmoothingQuality = 'high';
        g.drawImage(document.getElementById('cv'), 0, 0, 540, 960);
        return half.toDataURL('image/png');
    }, t);
    grain = { t, file: `${name}/grain/${frameName(t)}`, png: Buffer.from(dataUrl.split(',')[1], 'base64') };
  }
  const audio = await captureAudio(page);
  return { name, duration, timeline, frames, grain, audio };
}

// The story's sound, rendered offline with the prototype's own Web Audio
// graphs: every cue fired at its time, the drone running throughout.
// Math.random is seeded so the noise is the same on every run. Stored as a
// 10 ms RMS envelope, which is what the Rust mix is compared against.
async function captureAudio(page) {
  return page.evaluate(async () => {
    let seed = 1234567;
    Math.random = () => {
      seed |= 0; seed = (seed + 0x6D2B79F5) | 0;
      let r = Math.imul(seed ^ (seed >>> 15), 1 | seed);
      r = (r + Math.imul(r ^ (r >>> 7), 61 | r)) ^ r;
      return ((r ^ (r >>> 14)) >>> 0) / 4294967296;
    };
    const TL = window.__yush.TL, SR = 48000;
    const off = new OfflineAudioContext(1, Math.ceil(TL.TOT * SR), SR);
    let now = 0;
    const ctx = new Proxy(off, { get: (o, k) => (k === 'currentTime' ? now : typeof o[k] === 'function' ? o[k].bind(o) : o[k]) });
    window.__yush.audioOffline(ctx, off, t => { now = t; });
    const buf = await off.startRendering();
    const d = buf.getChannelData(0), n = SR / 100, rms = [];
    for (let i = 0; i < d.length; i += n) {
      let s = 0, m = Math.min(n, d.length - i);
      for (let j = 0; j < m; j++) s += d[i + j] * d[i + j];
      rms.push(+Math.sqrt(s / m).toFixed(6));
    }
    return { window: 0.01, sample_rate: SR, rms };
  });
}

async function main() {
  const executablePath = process.env.CHROMIUM || '/usr/bin/chromium';
  if (!existsSync(executablePath)) throw new Error(`Chromium not found at ${executablePath}; set CHROMIUM=/path/to/chrome`);
  const browser = await chromium.launch({
    executablePath,
    args: ['--disable-gpu', '--font-render-hinting=none', '--force-color-profile=srgb', '--disable-lcd-text'],
  });
  const version = browser.version();
  const scripts = (await readdir(SCRIPTS)).filter(f => f.endsWith('.yush')).sort();
  if (!scripts.length) throw new Error(`no .yush files in ${SCRIPTS}`);

  const results = [];
  let lights;
  try {
    const { page } = await openPrototype(browser);
    lights = await page.evaluate(() => Object.fromEntries(['valley', 'city', 'lake', 'studio'].map(n => [n, window.__yush.lights(n)])));
    for (const f of scripts) {
      const name = basename(f, '.yush');
      results.push(await captureScript(page, name, await readFile(join(SCRIPTS, f), 'utf8')));
    }
  } finally {
    await browser.close();
  }

  const manifest = {
    note: 'Generated by tools/golden/capture.mjs from reference/yush-prototype.html. Do not edit by hand.',
    canvas: [W, H],
    // Stored at half size: SSIM comparisons don't need full resolution, and the repo stays small.
    stored: [W / 2, H / 2],
    chromium: version,
    scripts: results.map(r => ({
      name: r.name,
      script: `tests/scripts/${r.name}.yush`,
      duration: r.duration,
      timeline: `${r.name}/timeline.json`,
      audio: `${r.name}/audio.json`,
      frames: r.frames.map(f => ({ t: f.t, full: f.full, scene: f.scene })),
      ...(r.grain ? { grain: { t: r.grain.t, file: r.grain.file } } : {}),
    })),
  };
  const files = new Map([['manifest.json', JSON.stringify(manifest, null, 2) + '\n']]);
  // Every world's lights (windows, bulbs), to check that Rust geometry and its seeded randomness match.
  files.set('lights.json', JSON.stringify(lights, null, 1) + '\n');
  for (const r of results) {
    files.set(`${r.name}/timeline.json`, r.timeline + '\n');
    files.set(`${r.name}/audio.json`, JSON.stringify(r.audio) + '\n');
    for (const f of r.frames) {
      files.set(f.full, f.fullPng);
      files.set(f.scene, f.scenePng);
    }
    if (r.grain) files.set(r.grain.file, r.grain.png);
  }

  if (VERIFY) {
    const diffs = [];
    for (const [rel, data] of files) {
      if (rel === 'manifest.json') continue; // chromium version may differ between machines
      const p = join(OUT, rel);
      if (!existsSync(p)) { diffs.push(`missing ${rel}`); continue; }
      const disk = await readFile(p);
      if (rel.endsWith('audio.json')) {
        // Chromium's audio thread can flip the last digit between runs.
        const a = JSON.parse(data).rms, b = JSON.parse(disk).rms;
        if (a.length !== b.length || a.some((v, i) => Math.abs(v - b[i]) > 1e-5)) diffs.push(`differs ${rel}`);
      } else if (!Buffer.from(data).equals(disk)) diffs.push(`differs ${rel}`);
    }
    if (diffs.length) { console.error(diffs.join('\n')); process.exit(1); }
    console.log(`verified ${files.size - 1} files: identical (audio envelopes within 1e-5)`);
    return;
  }

  await rm(OUT, { recursive: true, force: true });
  for (const [rel, data] of files) {
    const p = join(OUT, rel);
    await mkdir(dirname(p), { recursive: true });
    await writeFile(p, data);
  }
  for (const r of results) console.log(`${r.name}: ${r.duration.toFixed(3)} s, ${r.frames.length} frames`);
  console.log(`wrote ${files.size} files to ${OUT}`);
}

main().catch(e => { console.error(e.message || e); process.exit(1); });
