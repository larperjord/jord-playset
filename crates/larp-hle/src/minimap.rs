//! The minimap's zoom, build 1.0.2.1 only: the settings' `minimap_zoom` and
//! `minimap_zoom_expanded` rows (the normal minimap, and the minimap the
//! title zooms out for a while at D-pad Down).
//!
//! Each frame the minimap's camera update (`0x140b844e0`, a slot of the
//! minimap's view element) has the map manager work out its zoom into a
//! local (`[rsp+0x3c]`, through `r15`): the active zoom profile's value for
//! on foot or in a vehicle, times the script's factor and the expanded
//! minimap's (`manager+0x4a4`, set while `manager+0x487` is 1). It then
//! calls `0x1422c6460` (a speed factor, at most 15% closer) and multiplies
//! the local by it, clamps the result to the map's limits and eases the
//! minimap to it. The call is redirected and the local scaled before it, so
//! the title's clamp and easing still apply and nothing compounds: the
//! local is worked out anew each frame.
//!
//! The value is a magnification (larger is closer): the title's expanded
//! factor, read the first time the minimap is expanded, is logged, and
//! below 1 confirms it. A choice is how much more of the map shows (1.5x:
//! half as much again across), so the local is divided by it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use larp_game::settings::MinimapView;
use larp_loader::callhook::{self, Regs};

/// The first 16 hex digits of build 1.0.2.1's BLAKE3 hash.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// `0x140b84586: call 0x1422c6460` in the minimap's camera update, with
/// the zoom worked out at `[rsp+0x3c]` of the caller.
const ZOOM_CALL_SITE: usize = 0x00b8_4586;
const SPEED_FACTOR: usize = 0x022c_6460;
/// The caller's local the zoom is in.
const ZOOM_LOCAL: usize = 0x3c;

/// The map manager, a pointer (`crate::mapmouse` reads the same one).
const MAP_MGR: usize = 0x074f_c260;
/// `1` while the minimap is expanded (`0x1422dddf0` sets it, `0x1422ddea0` clears it).
const MGR_EXPANDED: usize = 0x487;
/// The expanded minimap's factor on the zoom, 1.0 while it is not.
const MGR_EXPANDED_FACTOR: usize = 0x4a4;

/// No choice takes the zoom below this, a guard against a bad value.
const LEAST_ZOOM: f32 = 1e-4;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// How much more of the map each view shows, `f32` bits; 0 the title's.
static CHOSEN: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static SAID_EXPANDED: AtomicBool = AtomicBool::new(false);
static SAID_CHANGED: AtomicBool = AtomicBool::new(false);

fn slot(view: MinimapView) -> usize {
    match view {
        MinimapView::Normal => 0,
        MinimapView::Expanded => 1,
    }
}

/// The option's value for `view` (`crate::settings`); `None` the title's.
pub fn set(view: MinimapView, wider: Option<f32>) {
    CHOSEN[slot(view)].store(wider.map_or(0, f32::to_bits), Ordering::Release);
}

/// The title's `zoom` for a view chosen `wider` times as wide (0: the title's).
fn zoomed(zoom: f32, wider: f32) -> f32 {
    if !(wider > 0.0) || wider == 1.0 || !zoom.is_finite() || zoom <= 0.0 {
        return zoom;
    }
    (zoom / wider).max(LEAST_ZOOM)
}

/// Before the speed factor is fetched: the minimap's zoom scaled.
unsafe extern "C" fn zoom_worked_out(regs: *mut Regs) {
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    // SAFETY: the title's map manager pointer, a static of the build checked at install.
    let mgr = unsafe { ((base + MAP_MGR) as *const usize).read_unaligned() };
    if mgr == 0 {
        return;
    }
    // SAFETY: the manager's fields, as the title's own expand and collapse write them.
    let (expanded, factor) = unsafe {
        (
            ((mgr + MGR_EXPANDED) as *const u8).read() == 1,
            ((mgr + MGR_EXPANDED_FACTOR) as *const f32).read_unaligned(),
        )
    };
    if expanded && !SAID_EXPANDED.swap(true, Ordering::Relaxed) {
        tracing::info!(factor, "minimap: expanded; the title's factor on its zoom (below 1: zoomed out)");
    }
    let view = if expanded { MinimapView::Expanded } else { MinimapView::Normal };
    let wider = f32::from_bits(CHOSEN[slot(view)].load(Ordering::Acquire));
    if wider == 0.0 {
        return;
    }
    // The caller's stack: the return address the call pushed, then the caller's frame.
    // SAFETY: `callhook`'s saved registers, on the stack of the call being made.
    let caller_rsp = unsafe { std::ptr::addr_of!((*regs).ret) } as usize + 8;
    let at = (caller_rsp + ZOOM_LOCAL) as *mut f32;
    // SAFETY: the caller's local `[rsp+0x3c]`, the zoom it multiplies after this call.
    let zoom = unsafe { at.read_unaligned() };
    let made = zoomed(zoom, wider);
    if made != zoom {
        if !SAID_CHANGED.swap(true, Ordering::Relaxed) {
            tracing::info!(title = zoom, made, wider, expanded, "minimap: zoom changed (F10, the minimap rows)");
        }
        // SAFETY: as above.
        unsafe { at.write_unaligned(made) };
    }
}

/// Redirects the call in the minimap's camera update, if the image is build
/// 1.0.2.1 (`blake3_hex`).
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!("minimap: not for this build, the minimap zoom options do nothing");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    // SAFETY: the caller's promise; the bytes are checked to be that call first.
    match unsafe { callhook::redirect_call(base + ZOOM_CALL_SITE, base + SPEED_FACTOR, zoom_worked_out) } {
        Ok(()) => tracing::info!("minimap: zoom hook installed (F10, the two minimap zoom rows)"),
        Err(e) => {
            BASE.store(0, Ordering::Relaxed);
            tracing::warn!(error = %e, "minimap: not hooked, the minimap zoom options do nothing");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_titles_zoom_is_left_by_default_and_divided_by_a_choice() {
        assert_eq!(zoomed(2.0, 0.0), 2.0);
        assert_eq!(zoomed(2.0, 1.0), 2.0);
        assert_eq!(zoomed(2.0, 2.0), 1.0);
        assert_eq!(zoomed(3.0, 0.75), 4.0);
    }

    #[test]
    fn a_bad_zoom_is_left_alone() {
        assert!(zoomed(f32::NAN, 2.0).is_nan());
        assert_eq!(zoomed(0.0, 2.0), 0.0);
        assert_eq!(zoomed(-1.0, 2.0), -1.0);
    }
}
