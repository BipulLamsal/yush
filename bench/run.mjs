#!/usr/bin/env node
// Token benchmark runner (see docs/BENCHMARK.md). Each job is a fresh,
// isolated Claude Code session in its own folder: project settings only, no
// MCP servers, no saved session. Run ./setup.sh first.
//
//   node bench/run.mjs --prompts p01,p05,p12 --arms yush,remotion --runs 1
//   node bench/run.mjs --all --runs 3
//
// Options: --model (default sonnet), --budget (USD cap per session, default
// 3), --timeout (minutes per session, default 30).
// Writes bench/runs/<stamp>/<job>/{stream.jsonl,work/} and appends one row
// per job to bench/results.csv.

import { spawn, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, symlinkSync, writeFileSync, appendFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const BENCH = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(BENCH, '..');
const CACHE = join(BENCH, '.cache');

const args = process.argv.slice(2);
const opt = (name, dflt) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : dflt;
};
const all = args.includes('--all');
const model = opt('model', 'sonnet');
const budget = opt('budget', '3');
const timeoutMin = Number(opt('timeout', '30'));
const runs = Number(opt('runs', '1'));
const arms = opt('arms', 'yush,remotion').split(',');
const prompts = readFileSync(join(BENCH, 'prompts.jsonl'), 'utf8').trim().split('\n').map(l => JSON.parse(l));
const wanted = all ? prompts : prompts.filter(p => opt('prompts', '').split(',').includes(p.id));
if (!wanted.length) {
  console.error('choose prompts with --prompts p01,p02 or --all');
  process.exit(1);
}
for (const a of arms) if (!['yush', 'remotion'].includes(a)) throw new Error(`unknown arm ${a}; arms: yush, remotion`);
if (!existsSync(join(CACHE, 'remotion-template', 'node_modules'))) throw new Error('run bench/setup.sh first');

// The prompt wording is the same for both arms apart from the tool line.
const COMMON =
  'Make it a 15–25 second vertical video (1080×1920) with sound, and save the final file as out.mp4 in the current folder. ' +
  "Work without asking questions and don't open a preview.";
const TOOL = {
  yush: 'Use Yush (the yush skill and CLI).',
  remotion: 'Use Remotion (the Remotion project in this folder and its skills).',
};

function prepare(arm, work) {
  mkdirSync(join(work, '.claude', 'skills'), { recursive: true });
  if (arm === 'yush') {
    mkdirSync(join(work, '.claude', 'skills', 'yush'), { recursive: true });
    cpSync(join(ROOT, 'skills', 'yush', 'SKILL.md'), join(work, '.claude', 'skills', 'yush', 'SKILL.md'));
    mkdirSync(join(work, 'bin'));
    symlinkSync(join(ROOT, 'target', 'release', 'yush'), join(work, 'bin', 'yush'));
  } else {
    // Hard links: a full copy of node_modules per job, instantly.
    spawnSync('cp', ['-al', join(CACHE, 'remotion-template') + '/.', work], { stdio: 'inherit' });
    const skills = join(CACHE, 'remotion-skills', 'skills');
    for (const s of readdirSync(skills)) cpSync(join(skills, s), join(work, '.claude', 'skills', s), { recursive: true });
  }
}

function runSession(work, text, streamPath) {
  return new Promise(res => {
    const env = { ...process.env, PATH: `${join(work, 'bin')}:${process.env.PATH}` };
    delete env.CLAUDECODE;
    delete env.CLAUDE_CODE_ENTRYPOINT;
    const child = spawn(
      'claude',
      [
        '-p', text,
        '--output-format', 'stream-json', '--verbose',
        '--model', model,
        '--setting-sources', 'project',
        '--strict-mcp-config', '--mcp-config', '{"mcpServers":{}}',
        '--no-session-persistence',
        '--max-budget-usd', budget,
        '--permission-mode', 'acceptEdits',
        '--allowedTools', 'Bash', 'Read', 'Write', 'Edit', 'Glob', 'Grep', 'Skill',
      ],
      { cwd: work, env, stdio: ['ignore', 'pipe', 'pipe'] },
    );
    let out = '';
    let err = '';
    child.stdout.on('data', d => (out += d));
    child.stderr.on('data', d => (err += d));
    const timer = setTimeout(() => child.kill('SIGTERM'), timeoutMin * 60_000);
    child.on('close', code => {
      clearTimeout(timer);
      writeFileSync(streamPath, out);
      if (err.trim()) writeFileSync(streamPath.replace(/\.jsonl$/, '.stderr.txt'), err);
      res(code);
    });
  });
}

/// Counts tools, checks, renders and failures from the session stream.
function analyse(arm, streamText) {
  const events = streamText.split('\n').filter(Boolean).flatMap(l => {
    try {
      return [JSON.parse(l)];
    } catch {
      return [];
    }
  });
  const init = events.find(e => e.type === 'system' && e.subtype === 'init') || {};
  const result = events.filter(e => e.type === 'result').pop() || {};
  const calls = new Map();
  const r = { toolCalls: 0, checks: 0, checkFails: 0, renders: 0, renderFails: 0 };
  for (const e of events) {
    for (const c of e.message?.content || []) {
      if (c.type === 'tool_use') {
        r.toolCalls++;
        calls.set(c.id, c);
      } else if (c.type === 'tool_result') {
        const call = calls.get(c.tool_use_id);
        const cmd = call?.name === 'Bash' ? String(call.input?.command || '') : '';
        const text = typeof c.content === 'string' ? c.content : JSON.stringify(c.content || '');
        const failed = c.is_error === true || /error(s)? found|Error:/i.test(text);
        if (arm === 'yush' && /\byush check\b/.test(cmd)) {
          r.checks++;
          if (failed) r.checkFails++;
        }
        const isRender = arm === 'yush' ? /\byush render\b/.test(cmd) : /remotion render/.test(cmd);
        if (isRender) {
          r.renders++;
          if (failed) r.renderFails++;
        }
      }
    }
  }
  const u = result.usage || {};
  return {
    ...r,
    repairs: r.checkFails + r.renderFails,
    skills: (init.skills || []).length,
    tools: (init.tools || []).length,
    mcp: (init.mcp_servers || []).length,
    input: u.input_tokens || 0,
    cacheWrite: u.cache_creation_input_tokens || 0,
    cacheRead: u.cache_read_input_tokens || 0,
    output: u.output_tokens || 0,
    // Reasoning is part of output; reported separately when the API gives it.
    thinking: u.output_tokens_details?.thinking_tokens ?? '',
    cost: result.total_cost_usd ?? '',
    turns: result.num_turns ?? '',
    apiMs: result.duration_api_ms ?? '',
    error: result.is_error ? result.subtype || 'error' : '',
  };
}

function probeVideo(file) {
  if (!existsSync(file)) return { exists: false };
  const p = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration:stream=codec_type,width,height', '-of', 'json', file], { encoding: 'utf8' });
  try {
    const j = JSON.parse(p.stdout);
    const v = j.streams.find(s => s.codec_type === 'video');
    return {
      exists: true,
      duration: Number(j.format.duration),
      audio: j.streams.some(s => s.codec_type === 'audio'),
      size: v ? `${v.width}x${v.height}` : '',
    };
  } catch {
    return { exists: true, unreadable: true };
  }
}

const COLUMNS = [
  'stamp', 'prompt', 'kind', 'arm', 'run', 'model', 'exit', 'error', 'wall_s', 'api_s', 'turns', 'tool_calls',
  'input', 'cache_write', 'cache_read', 'output', 'thinking', 'cost_usd', 'checks', 'check_fails', 'renders', 'render_fails', 'repairs',
  'mp4', 'duration_s', 'audio', 'size', 'valid', 'skills_loaded', 'tools_loaded', 'mcp_servers',
];
const csv = join(BENCH, 'results.csv');
if (!existsSync(csv)) writeFileSync(csv, COLUMNS.join(',') + '\n');
const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);

for (const p of wanted) {
  for (const arm of arms) {
    for (let k = 1; k <= runs; k++) {
      const job = `${p.id}-${arm}-r${k}`;
      const dir = join(BENCH, 'runs', stamp, job);
      const work = join(dir, 'work');
      mkdirSync(work, { recursive: true });
      prepare(arm, work);
      const text = `${p.prompt}\n\n${COMMON} ${TOOL[arm]}`;
      writeFileSync(join(dir, 'prompt.txt'), text + '\n');
      process.stdout.write(`${job}: running... `);
      const t0 = Date.now();
      const code = await runSession(work, text, join(dir, 'stream.jsonl'));
      const wall = (Date.now() - t0) / 1000;
      const a = analyse(arm, readFileSync(join(dir, 'stream.jsonl'), 'utf8'));
      const v = probeVideo(join(work, 'out.mp4'));
      const valid = v.exists && !v.unreadable && v.duration >= 15 && v.duration <= 25 && v.size === '1080x1920';
      const row = {
        stamp, prompt: p.id, kind: p.kind, arm, run: k, model, exit: code, error: a.error, wall_s: wall.toFixed(1),
        api_s: a.apiMs === '' ? '' : (a.apiMs / 1000).toFixed(1), turns: a.turns, tool_calls: a.toolCalls,
        input: a.input, cache_write: a.cacheWrite, cache_read: a.cacheRead, output: a.output, thinking: a.thinking,
        cost_usd: a.cost === '' ? '' : Number(a.cost).toFixed(4), checks: a.checks, check_fails: a.checkFails,
        renders: a.renders, render_fails: a.renderFails, repairs: a.repairs,
        mp4: v.exists ? 'yes' : 'no', duration_s: v.duration ? v.duration.toFixed(2) : '', audio: v.audio ? 'yes' : 'no',
        size: v.size || '', valid: valid ? 'yes' : 'no', skills_loaded: a.skills, tools_loaded: a.tools, mcp_servers: a.mcp,
      };
      appendFileSync(csv, COLUMNS.map(c => row[c]).join(',') + '\n');
      console.log(`${wall.toFixed(0)} s, $${row.cost_usd}, out ${row.output} tok (thinking ${row.thinking}), repairs ${a.repairs}, mp4 ${row.mp4} ${row.duration_s}s audio ${row.audio}, valid ${row.valid}`);
    }
  }
}
