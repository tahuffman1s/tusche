//! The panel held against a device made of numbers: what goes out, and what comes back.

use super::*;
use crate::present::{Flush, Options, Presenter, TopUp};
use crate::{Canvas, Ink, Pace};

const W: usize = 240;
const H: usize = 160;
/// The frame buffer's rows are longer than the panel is wide.
const STRIDE: usize = 256;

/// A driver that takes what it is sent and keeps it.
struct Fake {
    info: Info,
    fb: Vec<u8>,
    sent: Vec<UpdateReq>,
    /// The next so many updates are refused: no room.
    busy: usize,
    /// Every update is refused with this.
    broken: Option<i32>,
    /// A kernel before the flag, before a waveform: `EINVAL`.
    no_turn: bool,
    unknown: Vec<u32>,
}

impl Fake {
    /// eros at 25 degrees with its own waveform: fast 36 frames, direct 18, greys 60 and
    /// 120, at 85 a second. No top-up, as the driver comes.
    fn warm() -> Fake {
        let mut info = Info {
            width: W as u32,
            height: H as u32,
            frame_rate: 85,
            temperature: 25,
            ..Info::default()
        };
        for (number, frames) in [
            (0, 120),
            (1, 60),
            (2, 120),
            (3, 60),
            (6, 48),
            (7, 60),
            (8, 36),
            (9, 18),
        ] {
            info.frames[number] = frames;
        }
        Fake {
            info,
            fb: vec![255; STRIDE * H],
            sent: Vec::new(),
            busy: 0,
            broken: None,
            no_turn: false,
            unknown: Vec::new(),
        }
    }
}

impl Device for Fake {
    fn info(&mut self) -> io::Result<Info> {
        Ok(self.info)
    }

    fn update(&mut self, req: &UpdateReq) -> io::Result<()> {
        if let Some(errno) = self.broken {
            return Err(io::Error::from_raw_os_error(errno));
        }
        if (req.flags & UPD_TURN != 0 && self.no_turn) || self.unknown.contains(&req.waveform) {
            return Err(io::Error::from_raw_os_error(EINVAL));
        }
        if self.busy > 0 {
            self.busy -= 1;
            return Err(io::Error::from_raw_os_error(EBUSY));
        }
        self.sent.push(*req);
        Ok(())
    }

    fn pixels(&mut self) -> &mut [u8] {
        &mut self.fb
    }

    fn stride(&self) -> usize {
        STRIDE
    }
}

fn panel() -> ErosPanel<Fake> {
    ErosPanel::over(Fake::warm()).unwrap()
}

fn one(mode: Mode) -> [Update; 1] {
    [Update {
        rect: Rect::new(20, 40, 60, 20),
        mode,
    }]
}

/// A picture with a different byte at every dot of a row, so that a row copied to the
/// wrong place shows.
fn picture() -> Vec<u8> {
    (0..W * H).map(|i| ((i % W) ^ (i / W * 3)) as u8).collect()
}

fn frame(pixels: &[u8]) -> Frame<'_> {
    Frame {
        pixels,
        width: W,
        height: H,
    }
}

#[test]
fn the_calls_are_the_drivers() {
    // driver/kernel/eros_eink_uapi.h: _IOW('F', 0xe0, 32 bytes), _IOR('F', 0xe2, 152 bytes).
    assert_eq!((size_of::<UpdateReq>(), size_of::<Info>()), (32, 152));
    #[cfg(target_os = "linux")]
    assert_eq!(
        (fb::EROS_IOC_UPDATE, fb::EROS_IOC_INFO),
        (0x4020_46e0, 0x8098_46e2)
    );
}

#[test]
fn every_kind_of_update_goes_out_as_its_waveform() {
    let mut p = panel();
    let pic = picture();
    for (mode, waveform, flags) in [
        (Mode::Quick, wf::FAST, UPD_TURN),
        (Mode::Direct, wf::DIRECT, UPD_TURN),
        (Mode::Quick4, wf::DU4, 0),
        (Mode::Mono, wf::DU, 0),
        (Mode::Grey, wf::GC16, 0),
        (Mode::Flash, wf::GC16, UPD_FULL),
    ] {
        p.present(&frame(&pic), &one(mode)).unwrap();
        let u = *p.device().sent.last().unwrap();
        assert_eq!((u.waveform, u.flags), (waveform, flags), "{mode:?}");
        assert_eq!((u.x, u.y, u.width, u.height), (20, 40, 60, 20));
        assert_ne!(u.marker, 0);
    }
    // The rectangle of the picture is in the frame buffer, row for row, and nothing else.
    let fb = &p.device().fb;
    for y in 0..H {
        for x in 0..W {
            let inside = (20..80).contains(&x) && (40..60).contains(&y);
            assert_eq!(
                fb[y * STRIDE + x],
                if inside { pic[y * W + x] } else { 255 },
                "{x}, {y}"
            );
        }
    }
    p.set_sending(Sending {
        turn: false,
        gl16: true,
    });
    p.present(&frame(&pic), &one(Mode::Grey)).unwrap();
    p.present(&frame(&pic), &one(Mode::Quick)).unwrap();
    let n = p.device().sent.len();
    let (grey, quick) = (p.device().sent[n - 2], p.device().sent[n - 1]);
    assert_eq!(
        (grey.waveform, quick.waveform, quick.flags),
        (wf::GL16, wf::FAST, 0)
    );
}

#[test]
fn what_lies_off_the_panel_is_cut_and_a_wrong_frame_refused() {
    let mut p = panel();
    let pic = picture();
    let off = [
        Update {
            rect: Rect::new(-10, 150, 30, 30),
            mode: Mode::Quick,
        },
        Update {
            rect: Rect::new(300, 0, 20, 20),
            mode: Mode::Quick,
        },
    ];
    p.present(&frame(&pic), &off).unwrap();
    let sent = &p.device().sent;
    assert_eq!(
        sent.len(),
        1,
        "the one that lies off altogether is not sent"
    );
    assert_eq!(
        (sent[0].x, sent[0].y, sent[0].width, sent[0].height),
        (0, 150, 20, 10)
    );
    let small = Frame {
        pixels: &pic,
        width: W - 1,
        height: H,
    };
    assert_eq!(p.present(&small, &one(Mode::Quick)), Err(Refused::Failed));
    assert!(p.take_failure().is_some() && p.take_failure().is_none());
}

#[test]
fn no_room_is_full_and_anything_else_a_failure() {
    let mut p = panel();
    let pic = picture();
    p.device().busy = 1;
    assert_eq!(
        p.present(&frame(&pic), &one(Mode::Quick)),
        Err(Refused::Full)
    );
    assert!(p.take_failure().is_none());
    // The same again is taken, and nothing was lost meanwhile: the picture is there.
    p.present(&frame(&pic), &one(Mode::Quick)).unwrap();
    assert_eq!(p.device().sent.len(), 1);
    p.device().broken = Some(5); // EIO: the panel's power, a fault
    assert_eq!(
        p.present(&frame(&pic), &one(Mode::Quick)),
        Err(Refused::Failed)
    );
    assert_eq!(p.take_failure().unwrap().raw_os_error(), Some(5));
}

#[test]
fn a_kernel_before_the_flag_or_a_mode_is_sent_without() {
    let pic = picture();
    // Before EROS_UPD_TURN: refused once, then sent without from then on.
    let mut p = panel();
    p.device().no_turn = true;
    p.present(&frame(&pic), &one(Mode::Direct)).unwrap();
    p.present(&frame(&pic), &one(Mode::Quick)).unwrap();
    let flags: Vec<(u32, u32)> = p
        .device()
        .sent
        .iter()
        .map(|u| (u.waveform, u.flags))
        .collect();
    assert_eq!(flags, [(wf::DIRECT, 0), (wf::FAST, 0)]);
    // Before the direct mode: as the fast one, and the panel no longer says it has it.
    let mut p = panel();
    p.device().unknown = vec![wf::DIRECT];
    assert!(p.supports(Mode::Direct));
    p.present(&frame(&pic), &one(Mode::Direct)).unwrap();
    assert_eq!(p.device().sent[0].waveform, wf::FAST);
    assert_eq!(
        p.device().sent[0].flags,
        UPD_TURN,
        "the flag was not what was refused"
    );
    assert!(!p.supports(Mode::Direct));
    // Before the fast mode too: A2.
    let mut p = panel();
    p.device().unknown = vec![wf::DIRECT, wf::FAST];
    p.present(&frame(&pic), &one(Mode::Direct)).unwrap();
    assert_eq!(p.device().sent[0].waveform, wf::A2);
    assert_eq!(p.waveform(Mode::Quick), Some((wf::A2, UPD_TURN)));
    // A waveform every kernel has, refused: that is the request's fault, and a failure.
    let mut p = panel();
    p.device().unknown = vec![wf::DU];
    assert_eq!(
        p.present(&frame(&pic), &one(Mode::Mono)),
        Err(Refused::Failed)
    );
}

#[test]
fn a_top_up_goes_out_only_where_the_driver_has_one_and_copies_nothing() {
    let pic = picture();
    // As the driver comes (frames[10] 0): the panel says it has none, and one that is
    // sent all the same drives nothing.
    let mut p = panel();
    assert!(!p.supports(Mode::TopUp));
    p.present(&frame(&pic), &one(Mode::TopUp)).unwrap();
    assert!(p.device().sent.is_empty());
    // Switched on (sysfs top_up 1): 12 frames at 25 degrees.
    p.device().info.frames[wf::TOPUP as usize] = 12;
    p.refresh().unwrap();
    assert!(p.supports(Mode::TopUp));
    p.present(&frame(&pic), &one(Mode::TopUp)).unwrap();
    let u = p.device().sent[0];
    assert_eq!(
        (u.waveform, u.flags, u.width, u.height),
        (wf::TOPUP, 0, 60, 20)
    );
    assert!(
        p.device().fb.iter().all(|&b| b == 255),
        "the frame buffer is as the panel was last asked"
    );
    // With what moves, in one call: the quick part is copied, the top-up's is not.
    let both = [
        Update {
            rect: Rect::new(0, 0, 20, 20),
            mode: Mode::Direct,
        },
        Update {
            rect: Rect::new(100, 100, 20, 20),
            mode: Mode::TopUp,
        },
    ];
    p.present(&frame(&pic), &both).unwrap();
    let fb = &p.device().fb;
    assert_eq!(fb[5 * STRIDE + 5], pic[5 * W + 5]);
    assert_eq!(fb[105 * STRIDE + 105], 255);
    // A kernel that does not know it: no error, and not asked again.
    p.device().unknown = vec![wf::TOPUP];
    let before = p.device().sent.len();
    p.present(&frame(&pic), &one(Mode::TopUp)).unwrap();
    assert!(!p.supports(Mode::TopUp));
    assert_eq!(p.device().sent.len(), before);
}

#[test]
fn the_profile_is_what_the_driver_says() {
    let mut p = panel();
    let warm = p.profile();
    assert_eq!(
        (
            warm.quick_ms,
            warm.direct_ms,
            warm.grey_ms,
            warm.max_updates
        ),
        (423, 211, 1411, 64)
    );
    // Cooler: the driver's frames grow, and the profile with them once it is asked.
    for (number, frames) in [(2, 168), (8, 52), (9, 26), (10, 17)] {
        p.device().info.frames[number] = frames;
    }
    assert_eq!(p.profile(), warm);
    p.refresh().unwrap();
    let cool = p.profile();
    assert_eq!(
        (cool.quick_ms, cool.direct_ms, cool.top_up_ms, cool.grey_ms),
        (611, 305, 200, 1976)
    );
    // Cold: no fast mode. A2 is the quick mode, and there is no direct one.
    for number in [8, 9, 10] {
        p.device().info.frames[number] = 0;
    }
    p.refresh().unwrap();
    assert_eq!(p.profile().quick_ms, 564);
    assert!(!p.supports(Mode::Direct) && !p.supports(Mode::TopUp));
    assert_eq!(p.waveform(Mode::Direct), Some((wf::A2, UPD_TURN)));
}

#[test]
fn a_presenter_drives_it() {
    let mut p = panel();
    p.device().info.frames[wf::TOPUP as usize] = 12;
    p.refresh().unwrap();
    let profile = p.profile();
    let area = Rect::new(0, 0, W as u32, H as u32);
    let mut canvas = Canvas::new(W, H);
    canvas.set_tiles(area, 20);
    canvas.fill(Ink::White);
    canvas.take_damage(&mut Vec::new());
    let opts = Options {
        top_up: Some(TopUp {
            from: 0,
            ..TopUp::default()
        }),
        ..Options::default()
    }
    .with_profile(&profile);
    assert_eq!(opts.top_up.unwrap().takes_ms, 141);
    let mut show = Presenter::new(area, 20, Pace::of(&profile), opts);
    show.redrawn_quick(&canvas.frame());
    p.clear().unwrap();
    assert_eq!(p.device().sent[0].waveform, wf::INIT);
    // What moves goes direct, with the flag.
    canvas.disc(60, 60, 25, Ink::Black);
    assert!(matches!(
        show.flush_canvas(0, &mut p, &mut canvas).0,
        Flush::Sent { .. }
    ));
    let u = *p.device().sent.last().unwrap();
    assert_eq!((u.waveform, u.flags), (wf::DIRECT, UPD_TURN));
    assert_eq!(p.device().fb[60 * STRIDE + 60], 0);
    // A driver without room: owed, and sent when it has room again.
    canvas.disc(160, 100, 25, Ink::Black);
    p.device().busy = 1;
    assert_eq!(show.flush_canvas(40, &mut p, &mut canvas).0, Flush::Full);
    let mut sent = false;
    for now in (80..3000).step_by(40) {
        sent |= matches!(
            show.flush_canvas(now, &mut p, &mut canvas).0,
            Flush::Sent { .. }
        );
    }
    assert!(sent && p.device().fb[100 * STRIDE + 160] == 0);
    // And once it stands, it is topped up.
    assert!(
        p.device().sent.iter().any(|u| u.waveform == wf::TOPUP),
        "a top-up went out"
    );
}
