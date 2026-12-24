//! Emergency light bars light their surroundings more strongly
//! (`LARP_SIREN_LIGHTS=<factor>`, 1.0 to 4.0) and further
//! (`LARP_SIREN_RANGE=<factor>`, 1.0 to 4.0, by default the same factor),
//! build 1.0.2.1 (`b99f876b`, RVAs from the preferred base `0x140000000`).
//!
//! Every light of a vehicle passes one function while the frame's lights are
//! made (RVA `0x4db5e10`, three callers): `rcx` the vehicle's light
//! component, `rdx` the scene light being filled, `r8` the light's
//! definition in the vehicle's model.
//!
//! - Scene light: range f32 at `+0x40`, brightness f32 at `+0x44`, cone radius
//!   and height f32 at `+0x60`/`+0x64` (made from the range before the call),
//!   type u32 at `+0x84` (2: spot). It is filled anew for each frame, so
//!   scaling it at the function's entry never adds up.
//! - Definition: flags u32 at `+0xa0`, the hash of the bone's name u32 at
//!   `+0x110` (the title compares it with its headlight bones at
//!   `0x1281060`). Shared by every vehicle of the model; only read here.
//!
//! Two of the callers have put the brightness in the scene light before the
//! call. The third (`0x1f01a0`) keeps it in a register, multiplies it with
//! what `0x558dbb0` (a fade by distance and angle) returns right after, and
//! writes it at its end: there that returned value is scaled.
//!
//! Only lights on the bones `siren1`..`siren60` and `siren_glass1`..
//! `siren_glass60` are touched (loaded police models use up to `siren37`): headlights, indicators and the rest stay as
//! they are. The bones seen are logged once each, so a light bar on other
//! bones shows in the log.
//!
//! F10 sets both live (`siren_brightness`, `siren_range`); its default is the
//! launcher's value, 1 without one. The function is hooked on this build
//! either way, and at 1 and 1 changes nothing.
//!
//! The function was found from the source comments of Menyoo DX12
//! (github.com/joeplenty/menyoo-dx12, MIT) and checked against the title.

use std::cell::Cell;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use larp_loader::callhook::{self, Regs};

const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

const BUILD_LIGHT: usize = 0x04db_5e10;
/// The pushes and `sub rsp, 0xc8`: whole instructions, position independent.
const BUILD_LIGHT_PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xc8, 0, 0, 0,
];

/// In the third caller: the call of the fade, and where the hooked function
/// returns to there.
const FADE: usize = 0x0558_dbb0;
const FADE_CALL: usize = 0x001f_082d;
const FADE_CALLER_RET: usize = 0x001f_0815;

const LIGHT_RANGE: usize = 0x40;
const LIGHT_BRIGHTNESS: usize = 0x44;
const LIGHT_CONE_RADIUS: usize = 0x60;
const LIGHT_CONE_HEIGHT: usize = 0x64;
const LIGHT_TYPE: usize = 0x84;
const TYPE_SPOT: u32 = 2;

const DEF_FLAGS: usize = 0xa0;
const DEF_BONE: usize = 0x110;

/// Highest numbered light bar bone looked for.
const SIRENS: u32 = 60;
/// The top byte of a definition's flags on every light bar light seen loaded.
const FLAGS_EMERGENCY: u32 = 3;

const MAX_FACTOR: f32 = 4.0;
const MAX_RANGE: f32 = 4.0;
const RANGE_CAP: f32 = 500.0;
const BRIGHTNESS_CAP: f32 = 1.0e6;
const BONES_LOGGED: usize = 96;
/// Models of cars with a light bar logged, and one light in how many is looked at.
const MODELS_LOGGED: usize = 16;
const MODEL_EVERY: u64 = 61;
const REPORT_EVERY_MS: u64 = 1_000;

static FACTOR: AtomicU32 = AtomicU32::new(0x3f80_0000);
static RANGE: AtomicU32 = AtomicU32::new(0x3f80_0000);
static HOOKED: AtomicBool = AtomicBool::new(false);
static NEXT_REPORT_MS: AtomicU64 = AtomicU64::new(0);
static START: LazyLock<std::time::Instant> = LazyLock::new(std::time::Instant::now);
static BASE: AtomicUsize = AtomicUsize::new(0);
static FADE_AFTER: AtomicUsize = AtomicUsize::new(0);
static SIREN_BONES: LazyLock<Vec<u32>> = LazyLock::new(siren_bones);
static SEEN: [Seen; BONES_LOGGED] = [const { Seen::new() }; BONES_LOGGED];
static SIREN_CALLS: AtomicU64 = AtomicU64::new(0);
/// The model hashes seen, 0 for none yet, and how many of them are logged.
static MODELS: [AtomicU64; MODELS_LOGGED] = [const { AtomicU64::new(0) }; MODELS_LOGGED];
static MODELS_SAID: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// A light bar's light was just made for the third caller: its fade is next.
    static FADE_NEXT: Cell<bool> = const { Cell::new(false) };
    /// The return address of the fade being scaled, 0 for none.
    static FADE_RET: Cell<u64> = const { Cell::new(0) };
}

/// One bone seen, for the log: filled by the hook, reported by [`poll`].
struct Seen {
    bone: AtomicU32,
    flags: AtomicU32,
    kind: AtomicU32,
    range: AtomicU32,
    brightness: AtomicU32,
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
            brightness: AtomicU32::new(0),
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
    let mut v: Vec<u32> = (1..=SIRENS)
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

/// The launcher's brightness and range factors, 1 and 1 without any. Unset,
/// the range follows the brightness.
fn factors(lights: Option<&str>, range: Option<&str>) -> (f32, f32) {
    let brightness = parse(lights, MAX_FACTOR).unwrap_or(1.0);
    (brightness, parse(range, MAX_RANGE).unwrap_or(brightness))
}

/// What F10's default stands for.
pub fn launcher() -> (f32, f32) {
    static LAUNCHER: LazyLock<(f32, f32)> = LazyLock::new(|| {
        let var = |name| std::env::var(name).ok();
        factors(var("LARP_SIREN_LIGHTS").as_deref(), var("LARP_SIREN_RANGE").as_deref())
    });
    *LAUNCHER
}

/// F10's `siren_brightness`; `None` follows the launcher.
pub fn set_brightness(value: Option<f32>) {
    let v = value.map_or(launcher().0, |v| v.clamp(1.0, MAX_FACTOR));
    FACTOR.store(v.to_bits(), Ordering::Relaxed);
}

/// F10's `siren_range`; `None` follows the launcher.
pub fn set_range(value: Option<f32>) {
    let v = value.map_or(launcher().1, |v| v.clamp(1.0, MAX_RANGE));
    RANGE.store(v.to_bits(), Ordering::Relaxed);
}

/// The menu's line under the two rows.
pub fn status() -> String {
    if HOOKED.load(Ordering::Acquire) {
        String::new()
    } else {
        "Needs game version 1.0.2.1. Your choice is saved.".into()
    }
}

/// `v * factor` up to `cap`, never lowered; `None` for nothing to do.
fn scaled(v: f32, factor: f32, cap: f32) -> Option<f32> {
    if !v.is_finite() || v <= 0.0 || factor <= 1.0 {
        return None;
    }
    let new = (v * factor).min(cap);
    (new > v).then_some(new)
}

/// Hooks the function on build 1.0.2.1. Call before the title runs. The
/// factors come from the settings ([`set_brightness`], [`set_range`]).
pub fn install_for(blake3_hex: &str, base: usize) {
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        return;
    }
    LazyLock::force(&START);
    LazyLock::force(&SIREN_BONES);
    // SAFETY: the mapped image of this build before the title runs;
    // `hook_entry` compares the prologue first, and nothing jumps into it.
    match unsafe { callhook::hook_entry(base + BUILD_LIGHT, &BUILD_LIGHT_PROLOGUE, light_entered) } {
        Ok(()) => {
            BASE.store(base, Ordering::Relaxed);
            let fade = callhook::after_stub(fade_returned).and_then(|stub| {
                FADE_AFTER.store(stub, Ordering::Relaxed);
                // SAFETY: as above; the call there is compared first.
                unsafe { callhook::redirect_call(base + FADE_CALL, base + FADE, fade_entered) }
            });
            if let Err(e) = &fade {
                tracing::warn!("siren lights: the brightness of one kind of vehicle light stays as it is: {e}");
            }
            HOOKED.store(true, Ordering::Release);
            let of = |v: &AtomicU32| f32::from_bits(v.load(Ordering::Relaxed));
            tracing::info!(brightness = of(&FACTOR), range = of(&RANGE), fade = fade.is_ok(), "siren lights: hooked where vehicle lights are made");
        }
        Err(e) => tracing::warn!("siren lights: not in, the function's entry is not the code expected: {e}"),
    }
}

fn ptr_ok(at: usize) -> bool {
    at >= 0x1_0000 && at >> 47 == 0 && at & 3 == 0
}

unsafe extern "C" fn light_entered(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let (light, def, ret) = unsafe { ((*regs).rdx as usize, (*regs).r8 as usize, (*regs).ret as usize) };
    if !ptr_ok(light) || !ptr_ok(def) {
        return;
    }
    // SAFETY: the function's own arguments; it and its callers read these
    // same fields of both, and the light is the caller's to fill.
    let siren = unsafe { scale(light, def) };
    if siren && SIREN_CALLS.load(Ordering::Relaxed) % MODEL_EVERY == 1 {
        // SAFETY: as above.
        note_model(model_of(unsafe { (*regs).rcx }));
    }
    FADE_NEXT.set(siren && ret == BASE.load(Ordering::Relaxed) + FADE_CALLER_RET);
}

unsafe extern "C" fn fade_entered(regs: *mut Regs) {
    if FADE_NEXT.replace(false) && FADE_RET.get() == 0 {
        // SAFETY: `callhook`'s saved registers and return slot.
        unsafe {
            FADE_RET.set((*regs).ret);
            (*regs).ret = FADE_AFTER.load(Ordering::Relaxed) as u64;
        }
    }
}

unsafe extern "C" fn fade_returned(_rax: u64, slot: *mut u64) {
    // SAFETY: `after_stub`'s return slot and the value it keeps.
    unsafe {
        *slot = FADE_RET.replace(0);
        let fade = callhook::returned_f32(slot);
        *fade *= f32::from_bits(FACTOR.load(Ordering::Relaxed));
    }
}

/// Scales the light if it is a light bar's, and says whether it is.
///
/// # Safety
/// `light` is a scene light only this thread is filling, `def` a loaded light
/// definition (see the module).
unsafe fn scale(light: usize, def: usize) -> bool {
    // SAFETY: the caller's promise, for every read and write below.
    unsafe {
        let bone = ((def + DEF_BONE) as *const u32).read_unaligned();
        let range_at = (light + LIGHT_RANGE) as *mut f32;
        let range = range_at.read_unaligned();
        let brightness_at = (light + LIGHT_BRIGHTNESS) as *mut f32;
        let brightness = brightness_at.read_unaligned();
        let kind = ((light + LIGHT_TYPE) as *const u32).read_unaligned();
        let siren = SIREN_BONES.binary_search(&bone).is_ok();
        let flags = ((def + DEF_FLAGS) as *const u32).read_unaligned();
        // Ordinary traffic would fill the list before a police car comes by.
        if siren || flags >> 24 == FLAGS_EMERGENCY {
            note(bone, flags, kind, range, brightness);
        }
        if !siren {
            return false;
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
        if let Some(new) = scaled(brightness, f32::from_bits(FACTOR.load(Ordering::Relaxed)), BRIGHTNESS_CAP) {
            brightness_at.write_unaligned(new);
        }
        true
    }
}

/// Keeps the first light seen on each bone for the log.
fn note(bone: u32, flags: u32, kind: u32, range: f32, brightness: f32) {
    if bone == 0 {
        return;
    }
    for s in &SEEN {
        match s.bone.compare_exchange(0, bone, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => {
                s.flags.store(flags, Ordering::Relaxed);
                s.kind.store(kind, Ordering::Relaxed);
                s.range.store(range.to_bits(), Ordering::Relaxed);
                s.brightness.store(brightness.to_bits(), Ordering::Relaxed);
                s.state.store(1, Ordering::Release);
                return;
            }
            Err(there) if there == bone => return,
            Err(_) => {}
        }
    }
}

/// The model hash of the vehicle a light component (`rcx`) belongs to, read
/// the way the hooked function reads the vehicle (`0x4db5e6a`); 0 for none.
fn model_of(component: u64) -> u64 {
    let read = |at: u64| {
        // SAFETY: eight bytes readable just now.
        (crate::areadiag::readable_len(at, 8) == 8).then(|| unsafe { (at as *const u64).read_unaligned() })
    };
    read(component.wrapping_add(8))
        .and_then(|vehicle| read((vehicle & !0xf).wrapping_add(0x20)))
        .and_then(|info| read(info.wrapping_add(0x60)))
        .unwrap_or(0)
}

/// Keeps a model for the log, each once, in the order seen.
fn note_model(model: u64) {
    if model == 0 {
        return;
    }
    for m in &MODELS {
        match m.compare_exchange(0, model, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return,
            Err(there) if there == model => return,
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
        .chain((1..=SIRENS).flat_map(|n| [format!("siren{n}"), format!("siren_glass{n}")]))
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
    while let Some(m) = MODELS.get(MODELS_SAID.load(Ordering::Relaxed)) {
        let model = m.load(Ordering::Relaxed);
        if model == 0 {
            break;
        }
        MODELS_SAID.fetch_add(1, Ordering::Relaxed);
        tracing::info!(model = format_args!("{model:#018x}"), "siren lights: car with a light bar");
    }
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
            brightness = f32::from_bits(s.brightness.load(Ordering::Relaxed)),
            siren_lights_made = SIREN_CALLS.load(Ordering::Relaxed),
            "siren lights: emergency light seen (values before scaling)"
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
        assert_eq!(bones.len(), 2 * SIRENS as usize);
        assert!(bones.binary_search(&0xfbd3_e8db).is_ok(), "siren33, seen on a loaded police model");
        assert!(bones.windows(2).all(|w| w[0] < w[1]));
        assert!(bones.binary_search(&joaat(b"headlight_l")).is_err());
        assert_eq!(bone_name(joaat(b"siren7")), "siren7");
        assert_eq!(bone_name(0x1234), "0x00001234");
    }

    #[test]
    fn sirens_model_is_read_through_the_vehicle() {
        #[repr(align(16))]
        struct Aligned([u64; 16]);
        let mut info = Aligned([0; 16]);
        info.0[0x60 / 8] = 0x1234_5678;
        let mut vehicle = Aligned([0; 16]);
        vehicle.0[0x20 / 8] = info.0.as_ptr() as u64;
        // The vehicle's pointer carries flags in its low four bits.
        let component = [0u64, vehicle.0.as_ptr() as u64 | 5];
        assert_eq!(model_of(component.as_ptr() as u64), 0x1234_5678);
        assert_eq!(model_of(0), 0);
    }

    #[test]
    fn sirens_factors_parse_and_clamp() {
        assert_eq!(factors(None, None), (1.0, 1.0));
        assert_eq!(factors(Some(" "), None), (1.0, 1.0));
        assert_eq!(factors(None, Some("2")), (1.0, 2.0));
        assert_eq!(factors(Some("2"), None), (2.0, 2.0));
        assert_eq!(factors(Some("9"), Some("9")), (4.0, 4.0));
        assert_eq!(factors(Some("1"), Some("2")), (1.0, 2.0));
        assert_eq!(factors(Some("0.5"), Some("nan")), (1.0, 1.0));
        assert_eq!(factors(Some("x"), None), (1.0, 1.0));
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

    /// The hook bodies on made-up records. The factors are shared, so this is
    /// the only test that sets them.
    #[test]
    fn sirens_scale_only_light_bars() {
        FACTOR.store(2.0f32.to_bits(), Ordering::Relaxed);
        RANGE.store(3.0f32.to_bits(), Ordering::Relaxed);
        let mut light = [0u32; 0x100];
        let mut def = [0u32; 0x100];
        let mut run = |bone: &[u8], kind: u32| {
            light[LIGHT_RANGE / 4] = 10.0f32.to_bits();
            light[LIGHT_BRIGHTNESS / 4] = 50.0f32.to_bits();
            light[LIGHT_CONE_RADIUS / 4] = 4.0f32.to_bits();
            light[LIGHT_CONE_HEIGHT / 4] = 9.0f32.to_bits();
            light[LIGHT_TYPE / 4] = kind;
            def[DEF_BONE / 4] = joaat(bone);
            // SAFETY: both are ours and long enough for every field.
            let siren = unsafe { scale(light.as_mut_ptr() as usize, def.as_mut_ptr() as usize) };
            let f = |off: usize| f32::from_bits(light[off / 4]);
            (siren, f(LIGHT_RANGE), f(LIGHT_BRIGHTNESS), f(LIGHT_CONE_RADIUS), f(LIGHT_CONE_HEIGHT))
        };
        assert_eq!(run(b"headlight_l", TYPE_SPOT), (false, 10.0, 50.0, 4.0, 9.0));
        assert_eq!(run(b"indicator_lf", 1), (false, 10.0, 50.0, 4.0, 9.0));
        assert_eq!(run(b"siren3", TYPE_SPOT), (true, 30.0, 100.0, 12.0, 27.0));
        assert_eq!(run(b"siren_glass3", 1), (true, 30.0, 100.0, 4.0, 9.0));

        // The fade, through the real stub: scaled once when it is a light bar's.
        extern "C" fn fade() -> f32 {
            0.25
        }
        let stub = callhook::after_stub(fade_returned).unwrap() as u64;
        FADE_AFTER.store(stub as usize, Ordering::Relaxed);
        // SAFETY: `Regs` is plain data.
        let mut regs: Regs = unsafe { std::mem::zeroed() };
        regs.ret = 0x1234;
        // SAFETY: our own record.
        unsafe { fade_entered(&mut regs) };
        assert_eq!(regs.ret, 0x1234, "not a light bar's: left alone");
        FADE_NEXT.set(true);
        // SAFETY: as above.
        unsafe { fade_entered(&mut regs) };
        assert_eq!((regs.ret, FADE_NEXT.get()), (stub, false));
        // xmm0 as the stub keeps it, 0x18 below the return slot.
        let mut stack = [0u64; 4];
        stack[0] = u64::from(fade().to_bits());
        // SAFETY: the slot is the fourth word, the value the first.
        unsafe { fade_returned(0, stack.as_mut_ptr().add(3)) };
        assert_eq!((f32::from_bits(stack[0] as u32), stack[3], FADE_RET.get()), (0.5, 0x1234, 0));
    }
}
