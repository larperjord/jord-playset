//! Emergency light bars light their surroundings more strongly
//! (`LARP_SIREN_LIGHTS=<factor>`, 1.0 to 3.0) and further
//! (`LARP_SIREN_RANGE=<factor>`, 1.0 to 4.0, by default the same factor),
//! build 1.0.2.1 (`b99f876b`, RVAs from the preferred base `0x140000000`).
//!
//! Every light of a vehicle passes one function while the frame's lights are
//! made (RVA `0x4db5e10`, three callers): `rcx` the vehicle's light
//! component, `rdx` the scene light being filled, `r8` the light's
//! definition in the vehicle's model.
//!
//! - Scene light: range f32 at `+0x40`, cone radius and height f32 at
//!   `+0x60`/`+0x64` (made from the range before the call), type u32 at
//!   `+0x84` (2: spot). It is filled anew for each frame, so scaling the
//!   range at the function's entry never adds up.
//! - Definition: flags u32 at `+0xa0`, intensity f32 at `+0xac` (the callers
//!   read it after the call), a range multiplier f32 at `+0xfc` (the function
//!   applies it to the range), the hash of the bone's name u32 at `+0x110`
//!   (the title compares it with its headlight bones at `0x1281060`). It is
//!   shared by every vehicle of the model and stays loaded, so its intensity
//!   is scaled once: a table keyed by address keeps what was written, and a
//!   definition that still holds that value is left alone. One loaded anew at
//!   the same address holds the title's value again and is scaled again.
//!
//! Only lights on the bones `siren1`..`siren20` and `siren_glass1`..
//! `siren_glass20` are touched: headlights, indicators and the rest stay as
//! they are. The bones seen are logged once each, so a light bar on other
//! bones shows in the log.
//!
//! Without `LARP_SIREN_LIGHTS` (unset or empty) nothing is hooked. `1` hooks
//! and reports; `LARP_SIREN_LIGHTS=1` with `LARP_SIREN_RANGE=2` scales the
//! reach alone.
//!
//! The function was found from the source comments of Menyoo DX12
//! (github.com/joeplenty/menyoo-dx12, MIT) and checked against the title.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use larp_loader::callhook::{self, Regs};

const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

const BUILD_LIGHT: usize = 0x04db_5e10;
/// The pushes and `sub rsp, 0xc8`: whole instructions, position independent.
const BUILD_LIGHT_PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xc8, 0, 0, 0,
];

const LIGHT_RANGE: usize = 0x40;
const LIGHT_CONE_RADIUS: usize = 0x60;
const LIGHT_CONE_HEIGHT: usize = 0x64;
const LIGHT_TYPE: usize = 0x84;
const TYPE_SPOT: u32 = 2;

const DEF_FLAGS: usize = 0xa0;
const DEF_INTENSITY: usize = 0xac;
const DEF_BONE: usize = 0x110;

const MAX_FACTOR: f32 = 3.0;
const MAX_RANGE: f32 = 4.0;
const RANGE_CAP: f32 = 500.0;
const INTENSITY_CAP: f32 = 1.0e6;
/// Definitions remembered; past it the table starts over (a definition still
/// holding a scaled value would then be scaled again, so it is far above what
/// the models of one session hold).
const MAX_DEFS: usize = 1 << 16;
const BONES_LOGGED: usize = 96;
const REPORT_EVERY_MS: u64 = 1_000;

static FACTOR: AtomicU32 = AtomicU32::new(0x3f80_0000);
static RANGE: AtomicU32 = AtomicU32::new(0x3f80_0000);
static HOOKED: AtomicBool = AtomicBool::new(false);
static NEXT_REPORT_MS: AtomicU64 = AtomicU64::new(0);
static START: LazyLock<std::time::Instant> = LazyLock::new(std::time::Instant::now);
/// Address of a siren light's definition -> the intensity written there.
static WRITTEN: LazyLock<Mutex<HashMap<usize, u32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static SIREN_BONES: LazyLock<Vec<u32>> = LazyLock::new(siren_bones);
static SEEN: [Seen; BONES_LOGGED] = [const { Seen::new() }; BONES_LOGGED];
static SIREN_CALLS: AtomicU64 = AtomicU64::new(0);

/// One bone seen, for the log: filled by the hook, reported by [`poll`].
struct Seen {
    bone: AtomicU32,
    flags: AtomicU32,
    kind: AtomicU32,
    range: AtomicU32,
    intensity: AtomicU32,
    /// 0 empty, 1 filled, 2 logged.
    state: AtomicU32,
}

impl Seen {
    const fn new() -> Self {
        Self {
            bone: AtomicU32::new(0),
            flags: AtomicU32::new(0),
            kind: AtomicU32::new(0),
            range: AtomicU32::new(0),
            intensity: AtomicU32::new(0),
            state: AtomicU32::new(0),
        }
    }
}

const fn joaat(name: &[u8]) -> u32 {
    let mut h = 0u32;
    let mut i = 0;
    while i < name.len() {
        h = h.wrapping_add(name[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The hashes of the light bar bones, sorted.
fn siren_bones() -> Vec<u32> {
    let mut v: Vec<u32> = (1..=20)
        .flat_map(|n| [format!("siren{n}"), format!("siren_glass{n}")])
        .map(|s| joaat(s.as_bytes()))
        .collect();
    v.sort_unstable();
    v
}

/// A set value clamped to `1.0..=max`; `None` when unset, empty or not a
/// finite number.
fn parse(raw: Option<&str>, max: f32) -> Option<f32> {
    let v: f32 = raw?.trim().parse().ok()?;
    v.is_finite().then(|| v.clamp(1.0, max))
}

/// Intensity and range factors; `None` when `LARP_SIREN_LIGHTS` asks for
/// nothing (unset or empty).
fn factors(lights: Option<&str>, range: Option<&str>) -> Option<(f32, f32)> {
    if lights.is_none_or(|l| l.trim().is_empty()) {
        return None;
    }
    let intensity = parse(lights, MAX_FACTOR).unwrap_or(1.0);
    Some((intensity, parse(range, MAX_RANGE).unwrap_or(intensity)))
}

/// `v * factor` up to `cap`, never lowered; `None` for nothing to do.
fn scaled(v: f32, factor: f32, cap: f32) -> Option<f32> {
    if !v.is_finite() || v <= 0.0 || factor <= 1.0 {
        return None;
    }
    let new = (v * factor).min(cap);
    (new > v).then_some(new)
}

/// What to write over a definition's intensity `now`, given what was written
/// there before.
fn definition_write(written: Option<u32>, now: f32, factor: f32) -> Option<f32> {
    if written == Some(now.to_bits()) {
        return None;
    }
    scaled(now, factor, INTENSITY_CAP)
}

/// Hooks the function on build 1.0.2.1. Call before the title runs. Does
/// nothing at all while `LARP_SIREN_LIGHTS` is unset or empty.
pub fn install_for(blake3_hex: &str, base: usize) {
    let lights = std::env::var("LARP_SIREN_LIGHTS").ok();
    let range = std::env::var("LARP_SIREN_RANGE").ok();
    let Some((intensity, range)) = factors(lights.as_deref(), range.as_deref()) else { return };
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!("siren lights: not for this build, LARP_SIREN_LIGHTS does nothing");
        return;
    }
    FACTOR.store(intensity.to_bits(), Ordering::Relaxed);
    RANGE.store(range.to_bits(), Ordering::Relaxed);
    LazyLock::force(&START);
    LazyLock::force(&WRITTEN);
    LazyLock::force(&SIREN_BONES);
    // SAFETY: the mapped image of this build before the title runs;
    // `hook_entry` compares the prologue first, and nothing jumps into it.
    match unsafe { callhook::hook_entry(base + BUILD_LIGHT, &BUILD_LIGHT_PROLOGUE, light_entered) } {
        Ok(()) => {
            HOOKED.store(true, Ordering::Release);
            tracing::info!(intensity, range, "siren lights: hooked where vehicle lights are made");
        }
        Err(e) => tracing::warn!("siren lights: not in, the function's entry is not the code expected: {e}"),
    }
}

fn ptr_ok(at: usize) -> bool {
    at >= 0x1_0000 && at >> 47 == 0 && at & 3 == 0
}

unsafe extern "C" fn light_entered(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let (light, def) = unsafe { ((*regs).rdx as usize, (*regs).r8 as usize) };
    if !ptr_ok(light) || !ptr_ok(def) {
        return;
    }
    // SAFETY: the function's own arguments; it and its callers read these
    // same fields of both, and the light is the caller's to fill.
    unsafe { scale(light, def) };
}

/// Writes one f32 through the kernel: `false` instead of a fault where the
/// page is not writable.
fn write_f32(at: usize, v: f32) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let bytes = v.to_le_bytes();
    let mut done = 0usize;
    // SAFETY: our own process; four bytes from a local.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, bytes.as_ptr().cast(), 4, &mut done) };
    ok != 0 && done == 4
}

/// # Safety
/// `light` is a scene light only this thread is filling, `def` a loaded light
/// definition (see the module).
unsafe fn scale(light: usize, def: usize) {
    // SAFETY: the caller's promise, for every read and write below.
    unsafe {
        let bone = ((def + DEF_BONE) as *const u32).read_unaligned();
        let range_at = (light + LIGHT_RANGE) as *mut f32;
        let range = range_at.read_unaligned();
        let intensity_at = (def + DEF_INTENSITY) as *const AtomicU32;
        let kind = ((light + LIGHT_TYPE) as *const u32).read_unaligned();
        note(bone, ((def + DEF_FLAGS) as *const u32).read_unaligned(), kind, range, (*intensity_at).load(Ordering::Relaxed));
        if SIREN_BONES.binary_search(&bone).is_err() {
            return;
        }
        SIREN_CALLS.fetch_add(1, Ordering::Relaxed);
        if let Some(new) = scaled(range, f32::from_bits(RANGE.load(Ordering::Relaxed)), RANGE_CAP) {
            range_at.write_unaligned(new);
            if kind == TYPE_SPOT {
                for off in [LIGHT_CONE_RADIUS, LIGHT_CONE_HEIGHT] {
                    let at = (light + off) as *mut f32;
                    at.write_unaligned(at.read_unaligned() * (new / range));
                }
            }
        }
        let factor = f32::from_bits(FACTOR.load(Ordering::Relaxed));
        if factor > 1.0 {
            // Held across the read and the write: two threads making lights of
            // the same model must not both scale it.
            let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
            let now = f32::from_bits((*intensity_at).load(Ordering::Relaxed));
            if let Some(new) = definition_write(written.get(&def).copied(), now, factor) {
                if written.len() >= MAX_DEFS {
                    written.clear();
                }
                // Not writable: remembered as it is, so it is not tried again.
                let kept = if write_f32(def + DEF_INTENSITY, new) { new } else { now };
                written.insert(def, kept.to_bits());
            }
        }
    }
}

/// Keeps the first light seen on each bone for the log.
fn note(bone: u32, flags: u32, kind: u32, range: f32, intensity: u32) {
    if bone == 0 {
        return;
    }
    for s in &SEEN {
        match s.bone.compare_exchange(0, bone, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => {
                s.flags.store(flags, Ordering::Relaxed);
                s.kind.store(kind, Ordering::Relaxed);
                s.range.store(range.to_bits(), Ordering::Relaxed);
                s.intensity.store(intensity, Ordering::Relaxed);
                s.state.store(1, Ordering::Release);
                return;
            }
            Err(there) if there == bone => return,
            Err(_) => {}
        }
    }
}

/// A readable name for the common vehicle light bones.
fn bone_name(bone: u32) -> String {
    const PLAIN: [&str; 22] = [
        "headlight_l", "headlight_r", "taillight_l", "taillight_r", "indicator_lf", "indicator_rf", "indicator_lr",
        "indicator_rr", "brakelight_l", "brakelight_r", "brakelight_m", "reversinglight_l", "reversinglight_r",
        "neon_l", "neon_r", "neon_f", "neon_b", "extralight_1", "extralight_2", "extralight_3", "extralight_4",
        "interiorlight",
    ];
    PLAIN
        .iter()
        .map(|s| s.to_string())
        .chain((1..=20).flat_map(|n| [format!("siren{n}"), format!("siren_glass{n}")]))
        .find(|s| joaat(s.as_bytes()) == bone)
        .unwrap_or_else(|| format!("{bone:#010x}"))
}

/// Called from the pad poll: logs bones seen for the first time, at most once
/// a second. One atomic load while nothing is hooked.
pub fn poll() {
    if !HOOKED.load(Ordering::Acquire) {
        return;
    }
    let now = START.elapsed().as_millis() as u64;
    if now < NEXT_REPORT_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_REPORT_MS.store(now + REPORT_EVERY_MS, Ordering::Relaxed);
    for s in &SEEN {
        if s.state.compare_exchange(1, 2, Ordering::Acquire, Ordering::Relaxed).is_err() {
            continue;
        }
        let bone = s.bone.load(Ordering::Relaxed);
        tracing::info!(
            bone = bone_name(bone),
            siren = SIREN_BONES.binary_search(&bone).is_ok(),
            flags = format_args!("{:#x}", s.flags.load(Ordering::Relaxed)),
            kind = s.kind.load(Ordering::Relaxed),
            range = f32::from_bits(s.range.load(Ordering::Relaxed)),
            intensity = f32::from_bits(s.intensity.load(Ordering::Relaxed)),
            siren_lights_made = SIREN_CALLS.load(Ordering::Relaxed),
            "siren lights: vehicle light seen (values before scaling)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sirens_bone_hashes_are_the_titles() {
        assert_eq!(joaat(b"headlight_l"), 0x8f40_3980);
        assert_eq!(joaat(b"siren1"), 0x438a_db35);
        assert_eq!(joaat(b"siren20"), 0xb461_58a7);
        let bones = siren_bones();
        assert_eq!(bones.len(), 40);
        assert!(bones.windows(2).all(|w| w[0] < w[1]));
        assert!(bones.binary_search(&joaat(b"headlight_l")).is_err());
        assert_eq!(bone_name(joaat(b"siren7")), "siren7");
        assert_eq!(bone_name(0x1234), "0x00001234");
    }

    #[test]
    fn sirens_factors_parse_and_clamp() {
        assert_eq!(factors(None, Some("2")), None);
        assert_eq!(factors(Some(" "), None), None);
        assert_eq!(factors(Some("2"), None), Some((2.0, 2.0)));
        assert_eq!(factors(Some("9"), Some("9")), Some((3.0, 4.0)));
        assert_eq!(factors(Some("1"), Some("2")), Some((1.0, 2.0)));
        assert_eq!(factors(Some("0.5"), Some("nan")), Some((1.0, 1.0)));
        assert_eq!(factors(Some("x"), None), Some((1.0, 1.0)));
    }

    #[test]
    fn sirens_scaling_is_capped_and_never_lowers() {
        assert_eq!(scaled(10.0, 2.0, 500.0), Some(20.0));
        assert_eq!(scaled(400.0, 2.0, 500.0), Some(500.0));
        assert_eq!(scaled(600.0, 2.0, 500.0), None);
        assert_eq!(scaled(10.0, 1.0, 500.0), None);
        assert_eq!(scaled(f32::NAN, 2.0, 500.0), None);
        assert_eq!(scaled(0.0, 2.0, 500.0), None);
    }

    /// The whole hook body on made-up records. The factors and the table are
    /// shared, so this is the only test that sets them.
    #[test]
    fn sirens_scale_only_light_bars_and_definitions_once() {
        FACTOR.store(2.0f32.to_bits(), Ordering::Relaxed);
        RANGE.store(3.0f32.to_bits(), Ordering::Relaxed);
        let mut light = [0u32; 0x100];
        let mut def = [0u32; 0x100];
        let fill = |light: &mut [u32], kind: u32| {
            light[LIGHT_RANGE / 4] = 10.0f32.to_bits();
            light[LIGHT_CONE_RADIUS / 4] = 4.0f32.to_bits();
            light[LIGHT_CONE_HEIGHT / 4] = 9.0f32.to_bits();
            light[LIGHT_TYPE / 4] = kind;
        };
        let f = |b: &[u32], off: usize| f32::from_bits(b[off / 4]);
        def[DEF_INTENSITY / 4] = 50.0f32.to_bits();

        def[DEF_BONE / 4] = joaat(b"headlight_l");
        fill(&mut light, TYPE_SPOT);
        // SAFETY: both are ours and long enough for every field.
        unsafe { scale(light.as_mut_ptr() as usize, def.as_mut_ptr() as usize) };
        assert_eq!((f(&light, LIGHT_RANGE), f(&def, DEF_INTENSITY)), (10.0, 50.0));

        def[DEF_BONE / 4] = joaat(b"siren3");
        for _ in 0..3 {
            fill(&mut light, TYPE_SPOT);
            // SAFETY: as above.
            unsafe { scale(light.as_mut_ptr() as usize, def.as_mut_ptr() as usize) };
            assert_eq!(f(&light, LIGHT_RANGE), 30.0);
            assert_eq!((f(&light, LIGHT_CONE_RADIUS), f(&light, LIGHT_CONE_HEIGHT)), (12.0, 27.0));
            assert_eq!(f(&def, DEF_INTENSITY), 100.0);
        }
        // A point light keeps its cone fields; a definition loaded anew is scaled again.
        def[DEF_INTENSITY / 4] = 40.0f32.to_bits();
        fill(&mut light, 1);
        // SAFETY: as above.
        unsafe { scale(light.as_mut_ptr() as usize, def.as_mut_ptr() as usize) };
        assert_eq!((f(&light, LIGHT_CONE_RADIUS), f(&def, DEF_INTENSITY)), (4.0, 80.0));
    }
}
