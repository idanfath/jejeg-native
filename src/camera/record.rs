use crate::{camera::Camera, die, posture::Baseline};

use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Instant,
};

use super::ffmpeg::{ffmpeg, spawn};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_stop(_: i32) {
    STOP.store(true, Relaxed);
}

pub fn record(cam: &mut Camera, base: &Baseline, dir: PathBuf, fps: f32, seconds: f32) {
    unsafe {
        libc::umask(0o077);
        libc::signal(
            libc::SIGINT,
            on_stop as extern "C" fn(i32) as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGTERM,
            on_stop as extern "C" fn(i32) as libc::sighandler_t,
        );
    }
    fs::create_dir_all(&dir).unwrap_or_else(|e| die(format!("{}: {e}", dir.display())));
    let name = std::time::UNIX_EPOCH
        .elapsed()
        .map_or(0, |d| d.as_secs())
        .to_string();
    let video = dir.join(&name).with_extension("mkv");
    let (w, h) = cam.size();
    let mut enc = spawn({
        let mut c = ffmpeg(&[
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuyv422",
            "-s",
            &format!("{w}x{h}"),
            "-r",
            &fps.to_string(),
            "-i",
            "-",
            "-c:v",
            "ffv1",
            "-level",
            "3",
            "-pix_fmt",
            "yuv422p",
        ]);
        c.arg(&video).stdin(Stdio::piped());
        c
    });
    let mut pipe = enc.stdin.take().unwrap();
    let mut times = format!(
        "{w} {h} 2 {} {} {} {}\n",
        base.cy, base.size, base.nose_drop, base.roll
    );
    let (start, mut next, mut shown, mut n) = (Instant::now(), 0.0, u32::MAX, 0);
    let mut failed = None;
    println!("Recording. Just use your PC normally. Ctrl+C stops and saves.");
    while !STOP.load(Relaxed) && start.elapsed().as_secs_f32() < seconds {
        let r = cam.frame(|f| {
            let t = start.elapsed().as_secs_f32();
            if t < next - 0.01 {
                return Ok(());
            }
            next = (next + 1.0 / fps).max(t);
            times += &format!("{}\n", (t * 1000.0) as u32);
            n += 1;
            f.d.chunks_exact(f.stride)
                .try_for_each(|row| pipe.write_all(&row[..w * 2]))
        });
        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                failed = Some(format!("ffmpeg stopped: {e}"));
                break;
            }
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
        let s = start.elapsed().as_secs() as u32;
        if s != shown {
            shown = s;
            print!(
                "\r\x1b[K{}:{:02} of {}:{:02}",
                s / 60,
                s % 60,
                seconds as u32 / 60,
                seconds as u32 % 60
            );
            let _ = std::io::stdout().flush();
        }
    }
    drop(pipe);
    let ok = enc.wait().is_ok_and(|s| s.success());
    fs::write(video.with_extension("times"), times).unwrap_or_else(|e| die(e));
    println!();
    if let Some(e) = failed {
        eprintln!("jejeg: {e}");
    }
    if !ok {
        die("ffmpeg could not save the video");
    }
    let mb = fs::metadata(&video).map_or(0, |m| m.len()) as f32 / 1e6;
    println!(
        "Saved {n} frames ({:.1} per second), {mb:.0} MB\n\nnext:  jejeg replay {}",
        n as f32 / start.elapsed().as_secs_f32(),
        video.display()
    );
}
