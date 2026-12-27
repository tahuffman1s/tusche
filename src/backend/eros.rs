//! The e-ink driver of [eros](https://github.com/tahuffman1s/eros) as a [`Panel`]
//! (feature `eros`).
//!
//! The driver has a frame buffer of one byte a dot, 0 black to 255 white, as Tusche's
//! screens are, and takes updates of rectangles of it, each in a waveform
//! (`driver/kernel/eros_eink_uapi.h`). An update never waits for another: dots that are
//! idle start on the next frame. That is the panel Tusche was made for, and this module
//! is the little there is between the two:
//!
//! ```no_run
//! use tusche::backend::eros::ErosPanel;
//! use tusche::present::{Options, Presenter};
//! use tusche::{Canvas, Ink, Pace, Rect};
//!
//! let mut panel = ErosPanel::open("/dev/fb0")?;
//! let (w, h) = panel.size();
//! let area = Rect::new(0, 0, w as u32, h as u32 / 20 * 20);
//! let profile = panel.profile();
//! let mut canvas = Canvas::new(w, h);
//! canvas.set_tiles(area, 20);
//! let mut show = Presenter::new(area, 20, Pace::of(&profile), Options::default().with_profile(&profile));
//!
//! canvas.fill(Ink::White);
//! canvas.disc(300, 300, 40, Ink::Black);
//! show.flush_canvas(0, &mut panel, &mut canvas);
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! **It has not been run on a device.** The calls and their numbers are the driver's own
//! (the same ones `rosie-platform` makes on the device every day), and what goes out is
//! held against a device made of numbers in this module's tests; but nobody has yet
//! watched a panel driven through this type.
//!
//! What it does not do: it does not turn the picture (the frame buffer is as the panel
//! is mounted, 1200 by 825 on the PB970: a program that holds the device upright draws
//! turned), does not flash the panel white before its first picture (send one
//! [`Mode::Flash`] of the whole screen, or [`ErosPanel::clear`]), and does not wait.

use std::io;

use crate::panel::{Frame, Mode, Panel, Profile, Rect, Refused, Update};

/// The driver's waveforms (`EROS_WF_*`).
pub mod wf {
    pub const INIT: u32 = 0;
    pub const DU: u32 = 1;
    pub const GC16: u32 = 2;
    pub const GL16: u32 = 3;
    pub const A2: u32 = 6;
    pub const DU4: u32 = 7;
    /// The fast mode of two levels; `Info::frames[8]` is 0 where there is none.
    pub const FAST: u32 = 8;
    /// The direct mode; `Info::frames[9]` is 0 where there is none.
    pub const DIRECT: u32 = 9;
    /// The top-up; `Info::frames[10]` is 0 where there is none.
    pub const TOPUP: u32 = 10;
}

/// Drive every dot of the area, changed or not (`EROS_UPD_FULL`).
pub const UPD_FULL: u32 = 0x01;
/// Turn dots that are on their way round and do not wait for them (`EROS_UPD_TURN`).
pub const UPD_TURN: u32 = 0x04;

/// How many updates the driver holds at once (`EROS_MAX_UPDATES`).
pub const HOLDS: usize = 64;

/// `struct eros_update_req`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpdateReq {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub waveform: u32,
    pub flags: u32,
    pub marker: u32,
    pub reserved: u32,
}

/// `struct eros_info`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    /// Frames a second.
    pub frame_rate: u32,
    /// Degrees C, as last measured.
    pub temperature: i32,
    pub state: u32,
    pub faults: u32,
    /// How many frames each waveform takes now, by its number; 0: not there.
    pub frames: [u32; 16],
    pub waveform_name: [u8; 64],
}

impl Default for Info {
    fn default() -> Info {
        Info {
            width: 0,
            height: 0,
            frame_rate: 0,
            temperature: 0,
            state: 0,
            faults: 0,
            frames: [0; 16],
            waveform_name: [0; 64],
        }
    }
}

/// What the panel needs of the device: its frame buffer and the driver's two calls. The
/// real one is [`Fb`]; a program's tests can give another.
pub trait Device {
    /// `EROS_IOC_INFO`.
    fn info(&mut self) -> io::Result<Info>;
    /// `EROS_IOC_UPDATE`. A driver that holds too many updates answers `EBUSY`.
    fn update(&mut self, req: &UpdateReq) -> io::Result<()>;
    /// The frame buffer: rows of [`stride`](Device::stride) bytes.
    fn pixels(&mut self) -> &mut [u8];
    /// Bytes from one row of the frame buffer to the next.
    fn stride(&self) -> usize;
}

/// How a panel sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sending {
    /// Send what moves with `EROS_UPD_TURN`: a dot the picture changes its mind about
    /// turns round on the next frame, and the update does not wait for it. On as it
    /// comes; a kernel before the flag refuses it once and is then sent without.
    pub turn: bool,
    /// What [`Mode::Grey`] goes out as: `GL16` (the least flashing, which can leave
    /// faint shadows) where set, a partial `GC16` (changed dots only, exact) as it comes.
    pub gl16: bool,
}

impl Default for Sending {
    fn default() -> Sending {
        Sending {
            turn: true,
            gl16: false,
        }
    }
}

/// eros's e-ink driver as a panel.
pub struct ErosPanel<D: Device = Fb> {
    dev: D,
    info: Info,
    sending: Sending,
    marker: u32,
    /// The kernel refused the flag, the fast mode, the direct mode, the top-up: not
    /// asked for again.
    no_turn: bool,
    no_fast: bool,
    no_direct: bool,
    no_top_up: bool,
    failed: Option<io::Error>,
}

#[cfg(target_os = "linux")]
impl ErosPanel<Fb> {
    /// The panel behind a frame buffer device (`/dev/fb0`).
    pub fn open(path: impl AsRef<std::path::Path>) -> io::Result<ErosPanel<Fb>> {
        ErosPanel::over(Fb::open(path)?)
    }
}

impl<D: Device> ErosPanel<D> {
    /// The panel over a device. Asks the driver what it is.
    pub fn over(mut dev: D) -> io::Result<ErosPanel<D>> {
        let info = dev.info()?;
        let (w, h) = (info.width as usize, info.height as usize);
        if w == 0 || h == 0 || dev.stride() < w || dev.pixels().len() < dev.stride() * (h - 1) + w {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a frame buffer that does not hold the panel",
            ));
        }
        Ok(ErosPanel {
            dev,
            info,
            sending: Sending::default(),
            marker: 0,
            no_turn: false,
            no_fast: false,
            no_direct: false,
            no_top_up: false,
            failed: None,
        })
    }

    /// The panel's dots across and down: what a frame given to it must be.
    pub fn size(&self) -> (usize, usize) {
        (self.info.width as usize, self.info.height as usize)
    }

    pub fn set_sending(&mut self, sending: Sending) {
        self.sending = sending;
    }

    /// What the driver last said of itself.
    pub fn info(&self) -> &Info {
        &self.info
    }

    /// Ask the driver again: its modes take longer as the panel cools, and it has its
    /// fast, direct and top-up modes only when warm enough (and where its settings allow
    /// them). Nothing here keeps time, so the program calls this now and then (once a
    /// minute is plenty) and gives its presenter what [`profile`](ErosPanel::profile)
    /// then is. On an error the last answer stays.
    pub fn refresh(&mut self) -> io::Result<()> {
        self.info = self.dev.info()?;
        Ok(())
    }

    /// The panel's limits and times as the driver last gave them: for a [`Pace`] and for
    /// [`Options::with_profile`](crate::present::Options::with_profile). The quick mode
    /// is the fast one where there is one and `A2` where not; the direct mode and the
    /// top-up are the driver's own frames where it has them, and the usual guess (a half
    /// and a quarter of the quick mode) where not, which nothing then uses.
    ///
    /// [`Pace`]: crate::Pace
    pub fn profile(&self) -> Profile {
        let (rate, f) = (self.info.frame_rate, &self.info.frames);
        let quick = if self.has_fast() {
            f[wf::FAST as usize]
        } else {
            f[wf::A2 as usize]
        };
        let grey = f[self.grey() as usize];
        let mut p = Profile::of_frames(rate, quick, grey, HOLDS);
        if self.has_direct() {
            p = p.with_direct_frames(rate, f[wf::DIRECT as usize]);
        }
        if self.has_top_up() {
            p = p.with_top_up_frames(rate, f[wf::TOPUP as usize]);
        }
        p
    }

    /// Why the panel last answered [`Refused::Failed`], if it did since this was asked.
    pub fn take_failure(&mut self) -> Option<io::Error> {
        self.failed.take()
    }

    /// The whole panel flashed to white, from whatever it shows (`EROS_WF_INIT`): for
    /// the start of a program, when the panel still has what something else left on it
    /// and the driver takes it to be white. The frame buffer is made white with it.
    pub fn clear(&mut self) -> io::Result<()> {
        self.dev.pixels().fill(255);
        let req = UpdateReq {
            width: self.info.width,
            height: self.info.height,
            waveform: wf::INIT,
            flags: UPD_FULL,
            ..UpdateReq::default()
        };
        self.send(req)
    }

    pub fn device(&mut self) -> &mut D {
        &mut self.dev
    }

    fn has_fast(&self) -> bool {
        !self.no_fast && self.info.frames[wf::FAST as usize] > 0
    }

    fn has_direct(&self) -> bool {
        !self.no_direct && self.has_fast() && self.info.frames[wf::DIRECT as usize] > 0
    }

    fn has_top_up(&self) -> bool {
        !self.no_top_up && self.has_fast() && self.info.frames[wf::TOPUP as usize] > 0
    }

    fn grey(&self) -> u32 {
        if self.sending.gl16 {
            wf::GL16
        } else {
            wf::GC16
        }
    }

    /// The waveform and flags a kind of update goes out as now, or `None` for one that
    /// drives nothing here.
    pub fn waveform(&self, mode: Mode) -> Option<(u32, u32)> {
        let turn = if self.sending.turn && !self.no_turn {
            UPD_TURN
        } else {
            0
        };
        let quick = if self.has_fast() { wf::FAST } else { wf::A2 };
        Some(match mode {
            Mode::Quick => (quick, turn),
            // The driver itself plays it as its fast mode where it has no direct one; a
            // kernel that does not know the number at all is sent the fast mode.
            Mode::Direct if self.has_direct() => (wf::DIRECT, turn),
            Mode::Direct => (quick, turn),
            Mode::Quick4 => (wf::DU4, 0),
            Mode::Mono => (wf::DU, 0),
            Mode::Grey => (self.grey(), 0),
            Mode::Flash => (wf::GC16, UPD_FULL),
            Mode::TopUp if self.has_top_up() => (wf::TOPUP, 0),
            Mode::TopUp => return None,
        })
    }

    fn send(&mut self, mut req: UpdateReq) -> io::Result<()> {
        self.marker = self.marker.wrapping_add(1).max(1);
        req.marker = self.marker;
        loop {
            let refused = match self.dev.update(&req) {
                Err(e) if e.raw_os_error() == Some(EINVAL) => e,
                other => return other,
            };
            // A kernel before something that was asked for: without it from now on. The
            // flag first (it is the oldest that is new), then the waveform.
            if req.flags & UPD_TURN != 0 && !self.no_turn {
                req.flags &= !UPD_TURN;
                if self.dev.update(&req).is_ok() {
                    self.no_turn = true;
                    return Ok(());
                }
                // It was not the flag.
                req.flags |= UPD_TURN;
            }
            match req.waveform {
                wf::TOPUP => {
                    self.no_top_up = true;
                    return Ok(()); // nothing is driven, and nothing was to change
                }
                wf::DIRECT => {
                    self.no_direct = true;
                    req.waveform = wf::FAST;
                }
                wf::FAST => {
                    self.no_fast = true;
                    req.waveform = wf::A2;
                }
                _ => return Err(refused),
            }
        }
    }

    /// The rectangle of the frame into the frame buffer.
    fn copy(&mut self, frame: &Frame, r: Rect) {
        let (stride, w) = (self.dev.stride(), frame.width);
        let (x, y, rw) = (r.x as usize, r.y as usize, r.w as usize);
        let fb = self.dev.pixels();
        for row in y..y + r.h as usize {
            fb[row * stride + x..row * stride + x + rw]
                .copy_from_slice(&frame.pixels[row * w + x..row * w + x + rw]);
        }
    }

    fn fail(&mut self, e: io::Error) -> Refused {
        if e.raw_os_error() == Some(EBUSY) {
            return Refused::Full;
        }
        self.failed = Some(e);
        Refused::Failed
    }
}

// The same numbers on every Linux that eros runs on (asm-generic/errno-base.h).
const EBUSY: i32 = 16;
const EINVAL: i32 = 22;

impl<D: Device> Panel for ErosPanel<D> {
    /// The rectangles are copied into the frame buffer, all of them, and then asked for
    /// one by one. Where the driver takes some and then has no room, the answer is
    /// [`Refused::Full`] all the same, and a presenter sends the whole call again: that
    /// is safe here, because the frame buffer has the picture already and the driver
    /// drives only the dots that are other than asked, so what was taken is not driven
    /// twice.
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Refused> {
        let (w, h) = self.size();
        if frame.width != w || frame.height != h || frame.pixels.len() < w * h {
            let e = io::Error::new(
                io::ErrorKind::InvalidInput,
                "a frame that is not the panel's size",
            );
            return Err(self.fail(e));
        }
        let screen = Rect::new(0, 0, w as u32, h as u32);
        // A top-up is for what the panel was last asked to show: its part of the frame
        // is not copied, so the driver holds every dot against that picture.
        for u in updates.iter().filter(|u| u.mode != Mode::TopUp) {
            let r = u.rect.intersect(&screen);
            if !r.is_empty() {
                self.copy(frame, r);
            }
        }
        for u in updates {
            let r = u.rect.intersect(&screen);
            let Some((waveform, flags)) = self.waveform(u.mode) else {
                continue;
            };
            if r.is_empty() {
                continue;
            }
            let req = UpdateReq {
                x: r.x as u32,
                y: r.y as u32,
                width: r.w,
                height: r.h,
                waveform,
                flags,
                marker: 0,
                reserved: 0,
            };
            if let Err(e) = self.send(req) {
                return Err(self.fail(e));
            }
        }
        Ok(())
    }

    fn supports(&self, mode: Mode) -> bool {
        match mode {
            Mode::Direct => self.has_direct(),
            Mode::TopUp => self.has_top_up(),
            _ => true,
        }
    }

    /// Any update of a grey mode over a dot that a quick mode left short drives it, also
    /// where the picture has not changed: the driver knows those dots (its fast and
    /// direct states) from the ones that are where they should be.
    fn cleans_unchanged(&self) -> bool {
        true
    }
}

#[cfg(target_os = "linux")]
pub use fb::Fb;

/// Where there is no frame buffer device to open, [`ErosPanel`] is still there for a
/// [`Device`] of the program's own; this is only what the name stands for.
#[cfg(not(target_os = "linux"))]
pub enum Fb {}

#[cfg(not(target_os = "linux"))]
impl Device for Fb {
    fn info(&mut self) -> io::Result<Info> {
        match *self {}
    }
    fn update(&mut self, _: &UpdateReq) -> io::Result<()> {
        match *self {}
    }
    fn pixels(&mut self) -> &mut [u8] {
        match *self {}
    }
    fn stride(&self) -> usize {
        match *self {}
    }
}

#[cfg(target_os = "linux")]
mod fb {
    use super::{Device, Info, UpdateReq};
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    use std::path::Path;

    const fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> u32 {
        (dir << 30) | ((size as u32) << 16) | ((ty as u32) << 8) | nr as u32
    }
    const IOC_WRITE: u32 = 1;
    const IOC_READ: u32 = 2;
    pub(super) const EROS_IOC_UPDATE: u32 = ioc(IOC_WRITE, b'F', 0xe0, size_of::<UpdateReq>());
    pub(super) const EROS_IOC_INFO: u32 = ioc(IOC_READ, b'F', 0xe2, size_of::<Info>());
    const FBIOGET_FSCREENINFO: u32 = 0x4602;

    /// `struct fb_fix_screeninfo` (linux/fb.h).
    #[repr(C)]
    struct FbFixScreeninfo {
        id: [u8; 16],
        smem_start: libc::c_ulong,
        smem_len: u32,
        type_: u32,
        type_aux: u32,
        visual: u32,
        xpanstep: u16,
        ypanstep: u16,
        ywrapstep: u16,
        line_length: u32,
        mmio_start: libc::c_ulong,
        mmio_len: u32,
        accel: u32,
        capabilities: u16,
        reserved: [u16; 2],
    }

    /// The driver's frame buffer device, opened and mapped.
    pub struct Fb {
        file: File,
        map: *mut u8,
        len: usize,
        stride: usize,
    }

    impl Fb {
        pub fn open(path: impl AsRef<Path>) -> io::Result<Fb> {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_CLOEXEC)
                .open(path)?;
            let mut fb = Fb {
                file,
                map: std::ptr::null_mut(),
                len: 0,
                stride: 0,
            };
            let info = fb.info()?;
            // SAFETY: all-zero is a valid bit pattern for this plain C struct.
            let mut fix: FbFixScreeninfo = unsafe { std::mem::zeroed() };
            fb.call(FBIOGET_FSCREENINFO, &mut fix)?;
            let (stride, rows) = (fix.line_length as usize, info.height as usize);
            if stride < info.width as usize || rows == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "bad panel geometry",
                ));
            }
            let len = stride * rows;
            // SAFETY: a fresh shared mapping of an open file; the result is checked.
            let map = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fb.file.as_raw_fd(),
                    0,
                )
            };
            if map == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            fb.map = map as *mut u8;
            fb.len = len;
            fb.stride = stride;
            Ok(fb)
        }

        fn call<T>(&self, req: u32, arg: *mut T) -> io::Result<()> {
            loop {
                // SAFETY: `arg` points to a live struct of the size `req` was made for.
                let r = unsafe { libc::ioctl(self.file.as_raw_fd(), req as _, arg) };
                if r >= 0 {
                    return Ok(());
                }
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::EINTR) {
                    return Err(e);
                }
            }
        }
    }

    impl Drop for Fb {
        fn drop(&mut self) {
            if !self.map.is_null() {
                // SAFETY: the mapping made in `open`, of this length, and nothing else
                // holds it: `pixels` lends it only for as long as `self` is borrowed.
                unsafe { libc::munmap(self.map as *mut libc::c_void, self.len) };
            }
        }
    }

    impl Device for Fb {
        fn info(&mut self) -> io::Result<Info> {
            let mut i = Info::default();
            self.call(EROS_IOC_INFO, &mut i)?;
            Ok(i)
        }

        fn update(&mut self, req: &UpdateReq) -> io::Result<()> {
            let mut r = *req;
            self.call(EROS_IOC_UPDATE, &mut r)
        }

        fn pixels(&mut self) -> &mut [u8] {
            if self.map.is_null() {
                return &mut [];
            }
            // SAFETY: the mapping is `len` bytes, ours alone, and lives as long as `self`.
            unsafe { std::slice::from_raw_parts_mut(self.map, self.len) }
        }

        fn stride(&self) -> usize {
            self.stride
        }
    }
}

#[cfg(test)]
mod tests;
