//! F10's "Time of day" (`time_of_day`): moves the title's clock forward to a
//! chosen hour, build 1.0.2.1 (`b99f876b`).
//!
//! It calls what the title's scripts call for this (RVA `0x30139e0`, hour,
//! minute, second): on to the next day when that hour has passed today, then
//! the title's own set-time with its bookkeeping. Not a cheat to the title.
//! A save made afterwards keeps the new time, as with any passed time.
//!
//! A choice acts once, when it is changed in the world. What settings.ini
//! holds at the start is only remembered, and stepping past choices moves
//! nothing: the clock waits until one has stood for [`SETTLE_MS`].

use std::sync::LazyLock;
use std::sync::atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";
const ADVANCE_TO: usize = 0x0301_39e0;
const ADVANCE_TO_PROLOGUE: [u8; 10] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x30];
/// The title's date and time: weekday, day, month, year, then hour, minute
/// and second, i32 each.
const HOUR: usize = 0x0ab5_cdd0;

const SETTLE_MS: u64 = 1_000;
/// "Leave it to the game".
const LEAVE: i32 = -1;

static BASE: AtomicUsize = AtomicUsize::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
/// The choice as it stands, minutes after midnight.
static CHOICE: AtomicI32 = AtomicI32::new(LEAVE);
/// The choice still to be carried out, and when it was made.
static PENDING: AtomicI32 = AtomicI32::new(LEAVE);
static SINCE_MS: AtomicU64 = AtomicU64::new(0);
/// Frames seen by [`frame`], so the choice loaded before the title runs is
/// told from one made in play.
static FRAMES: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    START.elapsed().as_millis() as u64
}

/// The value of a choice as minutes after midnight.
fn minutes(value: Option<f64>) -> i32 {
    value.filter(|v| (0.0..1440.0).contains(v)).map_or(LEAVE, |v| v as i32)
}

/// Whether a choice standing since `since` is due at `now`.
fn due(pending: i32, since: u64, now: u64) -> bool {
    pending != LEAVE && now.saturating_sub(since) >= SETTLE_MS
}

/// F10's `time_of_day`, minutes after midnight; `None` leaves the clock alone.
pub fn set(value: Option<f64>) {
    let new = minutes(value);
    if CHOICE.swap(new, Ordering::Relaxed) == new || FRAMES.load(Ordering::Relaxed) == 0 {
        return;
    }
    SINCE_MS.store(now_ms(), Ordering::Relaxed);
    PENDING.store(new, Ordering::Release);
}

/// The menu's line under the row.
pub fn status() -> String {
    if BASE.load(Ordering::Acquire) == 0 {
        return "Needs game version 1.0.2.1 and mouse and keyboard support.".into();
    }
    String::new()
}

/// Call before the title runs.
pub fn install_for(blake3_hex: &str, base: usize) {
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        return;
    }
    // SAFETY: the mapped image of this build.
    let found = unsafe { std::slice::from_raw_parts((base + ADVANCE_TO) as *const u8, ADVANCE_TO_PROLOGUE.len()) };
    if found != ADVANCE_TO_PROLOGUE {
        tracing::warn!("time of day: the title's function is not the code expected, the row does nothing");
        return;
    }
    LazyLock::force(&START);
    BASE.store(base, Ordering::Release);
}

/// Called on the title's per-frame input update; `playing`: in the world and
/// not in its menus.
pub fn frame(playing: bool) {
    FRAMES.fetch_add(1, Ordering::Relaxed);
    let pending = PENDING.load(Ordering::Acquire);
    if !playing || !due(pending, SINCE_MS.load(Ordering::Relaxed), now_ms()) {
        return;
    }
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || PENDING.compare_exchange(pending, LEAVE, Ordering::AcqRel, Ordering::Relaxed).is_err() {
        return;
    }
    // SAFETY: the function checked by `install_for`, called as the title's
    // scripts do, on its input update in the world; the clock is its own data.
    unsafe {
        let clock = || {
            let at = (base + HOUR) as *const i32;
            (at.read_volatile(), at.add(1).read_volatile())
        };
        let before = clock();
        let advance_to: extern "win64" fn(i32, i32, i32) = std::mem::transmute(base + ADVANCE_TO);
        advance_to(pending / 60, pending % 60, 0);
        tracing::info!(?before, after = ?clock(), "time of day: moved the title's clock");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_choices_are_minutes_after_midnight() {
        assert_eq!(minutes(None), LEAVE);
        assert_eq!(minutes(Some(-1.0)), LEAVE);
        assert_eq!(minutes(Some(0.0)), 0);
        assert_eq!(minutes(Some(1320.0)), 22 * 60);
        assert_eq!(minutes(Some(1440.0)), LEAVE);
    }

    #[test]
    fn clock_waits_for_a_choice_to_settle() {
        assert!(!due(LEAVE, 0, 10_000));
        assert!(!due(60, 5_000, 5_999));
        assert!(due(60, 5_000, 6_000));
    }

    /// Shares the statics, so this is the only test that sets them.
    #[test]
    fn clock_acts_on_changes_in_play_only() {
        set(Some(1320.0));
        assert_eq!(PENDING.load(Ordering::Relaxed), LEAVE, "loaded at the start: remembered only");
        frame(false);
        set(Some(1320.0));
        assert_eq!(PENDING.load(Ordering::Relaxed), LEAVE, "not a change");
        set(Some(360.0));
        assert_eq!(PENDING.load(Ordering::Relaxed), 360);
        set(None);
        assert_eq!(PENDING.load(Ordering::Relaxed), LEAVE, "taken back before it settled");
    }
}
