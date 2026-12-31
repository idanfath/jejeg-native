mod answers;
mod ffmpeg;
pub mod record;
pub mod replay;
pub mod webcams;

use crate::vision::face::Frame;
use std::{ffi::CString, io, ptr};

const fn iowr(nr: u64, size: usize) -> u64 {
    3 << 30 | (size as u64) << 16 | (b'V' as u64) << 8 | nr
}
const S_FMT: u64 = iowr(5, 208);
const REQBUFS: u64 = iowr(8, 20);
const QUERYBUF: u64 = iowr(9, 88);
const QBUF: u64 = iowr(15, 88);
const DQBUF: u64 = iowr(17, 88);
const STREAMON: u64 = 1 << 30 | 4 << 16 | (b'V' as u64) << 8 | 18;
const CAPTURE: u32 = 1;
const MMAP: u32 = 1;
const YUYV: u32 = u32::from_le_bytes(*b"YUYV");

#[repr(C)]
#[derive(Default)]
struct Buffer {
    index: u32,
    kind: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    _p: u32,
    time: [u64; 2],
    timecode: [u32; 4],
    sequence: u32,
    memory: u32,
    offset: u64,
    length: u32,
    _r: [u32; 3],
}

pub struct Camera {
    fd: i32,
    w: usize,
    h: usize,
    stride: usize,
    bufs: Vec<(*mut u8, usize)>,
    continuous: bool,
    queued: usize,
}

fn ioctl<T>(fd: i32, req: u64, arg: &mut T) -> io::Result<()> {
    loop {
        if unsafe { libc::ioctl(fd, req as _, arg as *mut T) } >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

impl Camera {
    pub fn open(path: &str) -> Result<Camera, String> {
        Self::start(path, 1)
    }
    pub fn open_continuous(path: &str) -> Result<Camera, String> {
        let mut c = Self::start(path, 4)?;
        c.set_continuous(true)?;
        Ok(c)
    }
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    fn start(path: &str, buffers: u32) -> Result<Camera, String> {
        let c = CString::new(path).map_err(|e| e.to_string())?;
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(format!("can't open {path}: {}", io::Error::last_os_error()));
        }
        let mut cam = Camera {
            fd,
            w: 0,
            h: 0,
            stride: 0,
            bufs: Vec::new(),
            continuous: false,
            queued: 0,
        };
        let busy = |what: &str, e: io::Error| {
            if e.raw_os_error() == Some(libc::EBUSY) {
                format!(
                    "{path} is in use by another app (if it is Jejeg in the tray, pause it first)"
                )
            } else {
                format!("{path}: {what}: {e}")
            }
        };

        let mut fmt = [0u32; 52];
        fmt[0] = CAPTURE;
        fmt[2] = 640;
        fmt[3] = 480;
        fmt[4] = YUYV;
        fmt[5] = 1;
        ioctl(fd, S_FMT, &mut fmt).map_err(|e| busy("set format", e))?;
        if fmt[4] != YUYV {
            return Err(format!("{path} has no uncompressed (YUYV) mode"));
        }
        (cam.w, cam.h, cam.stride) = (fmt[2] as usize, fmt[3] as usize, fmt[6] as usize);

        let mut req = [buffers, CAPTURE, MMAP, 0, 0];
        ioctl(fd, REQBUFS, &mut req).map_err(|e| busy("request buffers", e))?;
        for index in 0..req[0] {
            let mut b = Buffer {
                index,
                kind: CAPTURE,
                memory: MMAP,
                ..Default::default()
            };
            ioctl(fd, QUERYBUF, &mut b).map_err(|e| busy("query buffer", e))?;
            let p = unsafe {
                libc::mmap(
                    ptr::null_mut(),
                    b.length as usize,
                    libc::PROT_READ,
                    libc::MAP_SHARED,
                    fd,
                    b.offset as i64,
                )
            };
            if p == libc::MAP_FAILED {
                return Err(format!("map camera buffer: {}", io::Error::last_os_error()));
            }
            cam.bufs.push((p as *mut u8, b.length as usize));
        }
        ioctl(fd, STREAMON, &mut CAPTURE.clone()).map_err(|e| busy("start", e))?;
        Ok(cam)
    }

    pub fn set_continuous(&mut self, on: bool) -> Result<(), String> {
        if on == self.continuous {
            return Ok(());
        }
        while self.queued > 0 {
            self.take()?;
        }
        self.continuous = on;
        if on {
            for i in 0..self.bufs.len() {
                self.give(i as u32)?;
            }
        }
        Ok(())
    }

    fn give(&mut self, index: u32) -> Result<(), String> {
        let mut b = Buffer {
            index,
            kind: CAPTURE,
            memory: MMAP,
            ..Default::default()
        };
        ioctl(self.fd, QBUF, &mut b).map_err(|e| format!("camera: {e}"))?;
        self.queued += 1;
        Ok(())
    }

    fn take(&mut self) -> Result<Buffer, String> {
        let mut p = libc::pollfd {
            fd: self.fd,
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            let n = unsafe { libc::poll(&mut p, 1, 5000) };
            if n > 0 {
                break;
            }
            if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err("the camera stopped sending frames".into());
        }
        let mut b = Buffer {
            kind: CAPTURE,
            memory: MMAP,
            ..Default::default()
        };
        ioctl(self.fd, DQBUF, &mut b).map_err(|e| format!("camera: {e}"))?;
        self.queued -= 1;
        Ok(b)
    }

    pub fn frame<R>(&mut self, f: impl FnOnce(&Frame) -> R) -> Result<R, String> {
        for _ in 0..5 {
            if !self.continuous {
                self.give(0)?;
            }
            let b = self.take()?;
            let (buf, len) = self.bufs[b.index as usize];
            let need = self.stride * self.h;
            let bad = b.flags & 0x40 != 0 || (b.bytesused as usize) < need || need > len;
            if bad {
                if self.continuous {
                    self.give(b.index)?;
                }
                continue;
            }
            let r = f(&Frame {
                w: self.w,
                h: self.h,
                stride: self.stride,
                d: unsafe { std::slice::from_raw_parts(buf, need) },
            });
            if self.continuous {
                self.give(b.index)?;
            }
            return Ok(r);
        }
        Err("the camera only sends damaged frames".into())
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            for &(p, n) in &self.bufs {
                libc::munmap(p as _, n);
            }
            libc::close(self.fd);
        }
    }
}
