//! A crosshair of the layer's for the first-person view
//! (`first_person_crosshair`).
//!
//! The title draws no reticle while the layer holds its view mode at 2
//! (`crate::firstperson`), a view no control of the title's reaches. The
//! layer draws a small white dot with a dark rim at the centre of the picture
//! instead (`larp_gpu::overlay::show_crosshair`, `larp_overlay::crosshair`):
//! with its other overlays, over the finished frame, so after frame
//! generation (never in what it interpolates) and at the HUD's brightness
//! (`hdr_paper_white`) on an HDR10 output.
//!
//! It shows while first person is held (the option on, not given back in a
//! vehicle by the vehicles row, nor in a scene the title films itself), the
//! player is in play (`crate::mouselook::pad_gameplay`: no frontend, pause,
//! map, pause or shop menu, weapon wheel nor modal) and F10 is closed. With
//! `aiming`, the default, only while aim is held on foot as well: a host
//! pad's left trigger past [`AIM_TRIGGER`] (or the keyboard's stand-in for
//! it), or, with mouse and keyboard on, a key or button bound to LT (the
//! right mouse button by default). In a vehicle the left trigger brakes, so
//! `aiming` shows nothing there; `always` does. The input poll decides
//! ([`update`], every 8 ms); the overlay changes only when the answer does.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// How far the left trigger is pulled (0 to 1) before it counts as aiming.
pub const AIM_TRIGGER: f32 = 0.3;

/// When the crosshair shows (`first_person_crosshair`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off = 0,
    /// While aim is held on foot (the default).
    Aiming = 1,
    Always = 2,
}

impl Mode {
    /// The setting's value (`larp_game::settings`: 0 off, 1 aiming, 2
    /// always); `None`, its default, is aiming.
    pub fn from_setting(value: Option<f64>) -> Self {
        match value {
            Some(v) if v < 0.5 => Self::Off,
            Some(v) if v >= 1.5 => Self::Always,
            _ => Self::Aiming,
        }
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Off,
            2 => Self::Always,
            _ => Self::Aiming,
        }
    }
}

static MODE: AtomicU8 = AtomicU8::new(Mode::Aiming as u8);
/// Aim held, as the input poll last found it ([`note_aim`]).
static AIM: AtomicBool = AtomicBool::new(false);

/// The option's value (`crate::settings`); the next poll follows it.
pub fn set(mode: Mode) {
    MODE.store(mode as u8, Ordering::Relaxed);
}

pub fn mode() -> Mode {
    Mode::from_u8(MODE.load(Ordering::Relaxed))
}

/// What the input poll found of aim (`crate::modules::gameinput`).
pub(crate) fn note_aim(held: bool) {
    AIM.store(held, Ordering::Relaxed);
}

/// Whether the crosshair shows: `mode`, first person `held` by the layer,
/// the player `in_play`, `aiming` on foot, and F10 `menu_open`.
pub fn decide(mode: Mode, held: bool, in_play: bool, aiming: bool, menu_open: bool) -> bool {
    let wanted = match mode {
        Mode::Off => false,
        Mode::Aiming => aiming,
        Mode::Always => true,
    };
    wanted && held && in_play && !menu_open
}

/// In a vehicle, as far as can be told (the seat reads only with mouse and
/// keyboard support on build 1.0.2.1; elsewhere the player counts as on foot).
fn in_vehicle() -> bool {
    matches!(crate::vehicle::seat_in_play(), Some(seat) if seat != crate::vehicle::Seat::None)
}

/// Decides from what stands now and shows or hides the crosshair. Each read
/// of the title is made only when the answer can still depend on it, so with
/// the option off, or first person not held, it costs two atomic loads.
pub(crate) fn update() {
    let mode = mode();
    let held = mode != Mode::Off && crate::firstperson::held();
    let menu_open = crate::modules::gameinput::f10_open();
    let aiming = held && mode == Mode::Aiming && AIM.load(Ordering::Relaxed) && !in_vehicle();
    let in_play = held && !menu_open && (mode == Mode::Always || aiming) && crate::mouselook::pad_gameplay();
    larp_gpu::overlay::show_crosshair(decide(mode, held, in_play, aiming, menu_open));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_only_when_held_in_play_with_the_menu_closed() {
        for mode in [Mode::Off, Mode::Aiming, Mode::Always] {
            for held in [false, true] {
                for in_play in [false, true] {
                    for aiming in [false, true] {
                        for menu_open in [false, true] {
                            let shown = decide(mode, held, in_play, aiming, menu_open);
                            let expected = match mode {
                                Mode::Off => false,
                                Mode::Aiming => held && in_play && aiming && !menu_open,
                                Mode::Always => held && in_play && !menu_open,
                            };
                            assert_eq!(shown, expected, "{mode:?} held={held} in_play={in_play} aiming={aiming} menu={menu_open}");
                        }
                    }
                }
            }
        }
        // The cases that matter, spelled out.
        assert!(decide(Mode::Aiming, true, true, true, false));
        assert!(!decide(Mode::Aiming, true, true, false, false), "not aiming");
        assert!(decide(Mode::Always, true, true, false, false), "always needs no aim");
        assert!(!decide(Mode::Always, false, true, false, false), "first person given back");
        assert!(!decide(Mode::Always, true, false, false, false), "paused or on the map");
        assert!(!decide(Mode::Always, true, true, false, true), "F10 open");
        assert!(!decide(Mode::Off, true, true, true, false));
    }

    #[test]
    fn the_settings_values_name_the_modes_and_default_to_aiming() {
        assert_eq!(Mode::from_setting(Some(0.0)), Mode::Off);
        assert_eq!(Mode::from_setting(Some(1.0)), Mode::Aiming);
        assert_eq!(Mode::from_setting(Some(2.0)), Mode::Always);
        assert_eq!(Mode::from_setting(None), Mode::Aiming);
        for mode in [Mode::Off, Mode::Aiming, Mode::Always] {
            assert_eq!(Mode::from_u8(mode as u8), mode);
        }
        assert_eq!(Mode::from_u8(9), Mode::Aiming);
    }
}
