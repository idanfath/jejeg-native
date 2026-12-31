use crate::die;

use std::{
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
};

pub fn ffmpeg(args: &[&str]) -> Command {
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(args)
        .process_group(0);
    c
}

pub fn spawn(mut c: Command) -> Child {
    c.spawn()
        .unwrap_or_else(|e| die(format!("can't run ffmpeg: {e}")))
}

pub fn decode(video: &Path) -> Child {
    let mut c = ffmpeg(&["-i"]);
    c.arg(video)
        .args([
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuyv422",
            "-",
        ])
        .stdout(Stdio::piped());
    spawn(c)
}
