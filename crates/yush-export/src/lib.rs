//! Video export: renders every frame, mixes the sound, and has ffmpeg (an
//! external binary) encode H.264 + AAC into an MP4.
//!
//! Frames go to ffmpeg through a bounded channel and a writer thread, so the
//! GPU renders the next frame while ffmpeg encodes the last one.

use std::fmt;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::sync_channel;
use std::time::Instant;
use yush_render::Renderer;
use yush_scene::{FrameOptions, Scene};

#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// 30 or 60.
    pub fps: u32,
    /// Output width in pixels; height is 16:9 of it (both even).
    pub width: u32,
    /// x264 quality (lower is better; 18 is visually lossless).
    pub crf: u8,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            fps: 30,
            width: 1080,
            crf: 18,
        }
    }
}

impl Options {
    pub fn height(&self) -> u32 {
        (self.width * 16 / 9) & !1
    }
}

/// What an export did.
#[derive(Debug, Clone)]
pub struct Report {
    pub frames: u32,
    pub duration: f64,
    pub seconds: f64,
}

impl Report {
    /// How many seconds of video were made per second of work.
    pub fn speed(&self) -> f64 {
        self.duration / self.seconds
    }
}

/// The number of frames for a story: the timeline duration at `fps`,
/// rounded to the nearest frame.
pub fn frame_count(duration: f64, fps: u32) -> u32 {
    (duration * fps as f64).round() as u32
}

/// Checks that ffmpeg can be run, with a message that says how to fix it.
pub fn check_ffmpeg() -> Result<(), Error> {
    match Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(s) if s.success() => Ok(()),
        _ => Err(Error("ffmpeg isn't installed or isn't on PATH. Install it (https://ffmpeg.org/download.html, or your package manager's `ffmpeg`) and try again.".into())),
    }
}

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Renders `scene` to an MP4 at `out`. `progress` is called after each
/// frame with (frames done, total).
pub fn export_mp4(
    scene: &Scene,
    renderer: &mut Renderer,
    out: &Path,
    opts: Options,
    mut progress: impl FnMut(u32, u32),
) -> Result<Report, Error> {
    if opts.fps != 30 && opts.fps != 60 {
        return Err(Error(format!("fps must be 30 or 60, not {}.", opts.fps)));
    }
    check_ffmpeg()?;
    let start = Instant::now();
    let tl = scene.timeline();
    let total = frame_count(tl.duration, opts.fps);
    let video_len = total as f64 / opts.fps as f64;
    let (w, h) = (opts.width, opts.height());

    // Sound first: it is quick, and ffmpeg reads it as a second input.
    let samples = yush_audio::mix(&scene.cues(), tl.start_mood, video_len);
    let wav = TempFile(std::env::temp_dir().join(format!(
        "yush-{}-{}.wav",
        std::process::id(),
        start.elapsed().as_nanos()
    )));
    {
        let f = std::fs::File::create(&wav.0).map_err(|e| {
            Error(format!(
                "can't write the temporary sound file {}: {e}.",
                wav.0.display()
            ))
        })?;
        let mut bw = BufWriter::new(f);
        yush_audio::write_wav(&mut bw, &samples)
            .and_then(|_| bw.flush())
            .map_err(|e| Error(format!("can't write the temporary sound file: {e}.")))?;
    }

    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{w}x{h}"),
            "-framerate",
            &opts.fps.to_string(),
            "-i",
            "pipe:0",
        ])
        .arg("-i")
        .arg(&wav.0)
        .args(["-map", "0:v", "-map", "1:a"])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            &opts.crf.to_string(),
        ])
        .args([
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv",
            "-pix_fmt",
            "yuv420p",
        ])
        .args([
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
        ])
        .args([
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
            "-shortest",
        ])
        .arg(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error(format!("can't start ffmpeg: {e}.")))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });

    let (tx, rx) = sync_channel::<Vec<u8>>(3);
    let writer = std::thread::spawn(move || -> std::io::Result<()> {
        for frame in rx {
            stdin.write_all(&frame)?;
        }
        stdin.flush()
    });
    let opts_frame = FrameOptions::default();
    let mut send_failed = false;
    for i in 0..total {
        let t = i as f64 / opts.fps as f64;
        let pixels = renderer.render(&scene.frame(t, opts_frame), w, h);
        if tx.send(pixels).is_err() {
            send_failed = true;
            break;
        }
        progress(i + 1, total);
    }
    drop(tx);
    let write_result = writer.join().expect("writer thread");
    let status = child
        .wait()
        .map_err(|e| Error(format!("ffmpeg didn't finish: {e}.")))?;
    let ffmpeg_err = err_reader.join().unwrap_or_default();
    if !status.success() || send_failed || write_result.is_err() {
        let detail = ffmpeg_err.trim();
        return Err(Error(format!(
            "ffmpeg failed while encoding {}{}",
            out.display(),
            if detail.is_empty() {
                ".".to_string()
            } else {
                format!(":\n{detail}")
            }
        )));
    }
    Ok(Report {
        frames: total,
        duration: video_len,
        seconds: start.elapsed().as_secs_f64(),
    })
}
