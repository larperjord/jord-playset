//! Emergency light bars light their surroundings more strongly
//! (`LARP_SIREN_LIGHTS=<factor>`, 1.0 to 3.0), build 1.0.2.1 (`b99f876b`,
//! RVAs from the preferred base `0x140000000`).
//!
//! The title's siren settings are carcols-style parsed metadata: a container
//! class (vtable `0x146503170`, 0xe8 bytes, fourteen `atArray`s) whose
//! array at `+0x38` holds `sirenSettings` of 0x5e8 bytes each: `id` (u8)
//! at `+0x00`, the header up to `useRealLights` at `+0x38`, twenty siren
//! lights of 0x48 bytes from `+0x3c`, the name (`ConstString`) at `+0x5e0`.
//! In one siren light: corona intensity at `+0x28`, `intensity` at `+0x3c`,
//! the bools `scale`/`rotate`/`flash`/`light`/`spotLight`/`castShadows` at
//! `+0x42..=+0x47` (`light` set: the entry spawns a real light). These
//! offsets are the parser descriptors' own offset tables.
//!
//! Where the loaded data lives is not known from the executable alone: the
//! only static instance (`0x148fe0738`, built by the static initialiser) is
//! referenced by nothing else. So this module is also the probe:
//!
//! 1. Every few seconds in the world it reads the static instance and every
//!    container the title constructed since start (the constructor
//!    `0x145c708f0` is hooked at its entry to record `this` and the caller,
//!    the destructor `0x14375fb80` to forget it), checks each defensively,
//!    and logs once what it found (cheap).
//!
//! Without `LARP_SIREN_LIGHTS` (unset or empty) the module is inert: nothing
//! is hooked, nothing is logged, and `poll` returns after one atomic load.
//! Any set value, `1` or `1.0` included, installs the probe; only a factor
//! above 1.0 also writes.
//! 2. With a factor above 1.0 it multiplies `intensity` by the factor and
//!    the corona intensity by its square root for siren lights with `light`
//!    set, in every container that passes the checks. A side table keyed
//!    by (settings id, occurrence of that id, light, field) holds what was
//!    there and what was written: a value still equal to what was written
//!    is left alone, any other value is a new original (a reload) and is
//!    scaled. Headlights, tail, brake, indicator and every other light are
//!    not siren settings and are never read or written.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use larp_loader::callhook::{self, Regs};

const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// Container constructor and destructor, with their first bytes (the
/// constructor's `lea rax, [rip + ..]` names the vtable at `0x146503170`).
const CTOR: usize = 0x05c7_08f0;
const CTOR_BYTES: [u8; 12] = [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8d, 0x05, 0x74, 0x28, 0x89, 0x00];
const DTOR: usize = 0x0375_fb80;
const DTOR_BYTES: [u8; 16] = [
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x05, 0xe0, 0x35, 0xda, 0x02,
];
/// Whole instructions hooked: `push rsi; sub rsp, 0x20` / `push r14; push rsi; push rdi; push rbx`.
const CTOR_HOOKED: usize = 5;
const DTOR_HOOKED: usize = 5;
/// The static initialiser's `lea rcx, [rip + ..]` of the static instance (`0x145c6ff36`).
const STATIC_INIT_LEA: usize = 0x05c6_ff36;
const STATIC_INIT_LEA_BYTES: [u8; 7] = [0x48, 0x8d, 0x0d, 0xfb, 0x07, 0x37, 0x03];
const STATIC_INSTANCE: usize = 0x08fe_0738;
const VTABLE: usize = 0x0650_3170;

const SIRENS_ARRAY_OFF: usize = 0x38;
const SETTINGS_SIZE: usize = 0x5e8;
const LIGHTS_OFF: usize = 0x3c;
const LIGHT_SIZE: usize = 0x48;
const LIGHTS: usize = 20;
const NAME_OFF: usize = 0x5e0;
const USE_REAL_LIGHTS_OFF: usize = 0x38;
const CORONA_INTENSITY: usize = 0x28;
const INTENSITY: usize = 0x3c;
const BOOLS: std::ops::RangeInclusive<usize> = 0x42..=0x47;
const LIGHT_FLAG: usize = 0x45;
const MAX_SETTINGS: usize = 1024;

/// Same pause/frontend globals `crate::vehicle` reads for "in play".
const UI_FRONTEND_ACTIVE: usize = 0x0984_8c01;
const USER_PAUSE: usize = 0x0abb_e2e0;
const MENU_PAUSE: usize = 0x0abb_e2e1;
const SYS_PAUSE: usize = 0x0744_6278;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;

const PASS_EVERY_MS: u64 = 5_000;
const WARN_AFTER_MS: u64 = 60_000;
const MAX_RECORDS: usize = 64;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The factor as f32 bits; 1.0 writes nothing.
static FACTOR: AtomicU32 = AtomicU32::new(0x3f80_0000);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static NEXT_PASS_MS: AtomicU64 = AtomicU64::new(0);
static FIRST_IN_WORLD_MS: AtomicU64 = AtomicU64::new(0);
static PASS_BUSY: AtomicBool = AtomicBool::new(false);
static VALIDATED_LOGGED: AtomicBool = AtomicBool::new(false);
static WARNED: AtomicBool = AtomicBool::new(false);
static WORLD_LOGGED: AtomicBool = AtomicBool::new(false);

/// A container the title constructed: its address, when (ms since start),
/// and the constructor's return address as an RVA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Record {
    at: usize,
    ms: u64,
    caller_rva: usize,
}

static RECORDS: Mutex<Vec<Record>> = Mutex::new(Vec::new());
static DROPPED_RECORDS: AtomicUsize = AtomicUsize::new(0);
static TABLE: LazyLock<Mutex<SideTable>> = LazyLock::new(|| Mutex::new(SideTable::default()));

fn now_ms() -> u64 {
    START.elapsed().as_millis() as u64 + 1
}

/// `LARP_SIREN_LIGHTS`: `None` for unset, empty, unparsable or 1.0 (nothing
/// written), else the factor clamped to 1.0..=3.0.
fn parse_factor(raw: Option<&str>) -> Option<f32> {
    let v: f32 = raw?.trim().parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    let v = v.clamp(1.0, 3.0);
    (v > 1.0).then_some(v)
}

/// Whether `LARP_SIREN_LIGHTS` asks for the module at all: set and not
/// empty (any value, `1` or `1.0` included, keeps the probe).
fn requested(raw: Option<&str>) -> bool {
    raw.is_some_and(|r| !r.trim().is_empty())
}

fn factor() -> f32 {
    f32::from_bits(FACTOR.load(Ordering::Relaxed))
}

/// Installs the container probe (and, with `LARP_SIREN_LIGHTS` above 1.0,
/// the scaling) on build 1.0.2.1. Call before the title runs. Does nothing
/// at all (no hook, no log line) while `LARP_SIREN_LIGHTS` is unset or empty.
pub fn install_for(blake3_hex: &str, base: usize) {
    let raw = std::env::var("LARP_SIREN_LIGHTS").ok();
    if !requested(raw.as_deref()) {
        return;
    }
    let factor = parse_factor(raw.as_deref());
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        if factor.is_some() {
            tracing::warn!("siren lights: not for this build, LARP_SIREN_LIGHTS does nothing");
        }
        return;
    }
    if factor.is_none() {
        tracing::info!(value = raw.as_deref().unwrap_or(""), "siren lights: LARP_SIREN_LIGHTS is 1.0 or not a number, nothing is written");
    }
    // SAFETY: the mapped image of build 1.0.2.1; `.text` reads of fixed length.
    let shapes_ok = unsafe {
        bytes_at(base + CTOR, CTOR_BYTES.len()) == CTOR_BYTES
            && bytes_at(base + DTOR, DTOR_BYTES.len()) == DTOR_BYTES
            && bytes_at(base + STATIC_INIT_LEA, STATIC_INIT_LEA_BYTES.len()) == STATIC_INIT_LEA_BYTES
    };
    if !shapes_ok {
        tracing::warn!("siren lights: the siren settings container code is not this build's shape, probe and scaling stay off");
        return;
    }
    LazyLock::force(&START);
    if let Some(f) = factor {
        FACTOR.store(f.to_bits(), Ordering::Relaxed);
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: build 1.0.2.1 image, no title thread runs yet; `hook_entry`
    // compares the prologue before writing.
    let ctor = unsafe { callhook::hook_entry(base + CTOR, &CTOR_BYTES[..CTOR_HOOKED], ctor_entered) };
    // SAFETY: as above.
    let dtor = unsafe { callhook::hook_entry(base + DTOR, &DTOR_BYTES[..DTOR_HOOKED], dtor_entered) };
    match (&ctor, &dtor) {
        (Ok(()), Ok(())) => {}
        _ => tracing::warn!(
            ctor = ?ctor.as_ref().err().map(|e| e.to_string()),
            dtor = ?dtor.as_ref().err().map(|e| e.to_string()),
            "siren lights: container constructor/destructor not hooked, only the static instance is probed"
        ),
    }
    tracing::info!(
        factor = factor.unwrap_or(1.0),
        writes = factor.is_some(),
        "siren lights: probe installed (siren settings containers checked every 5 s in the world)"
    );
}

/// # Safety
/// `at..at + n` is mapped.
unsafe fn bytes_at(at: usize, n: usize) -> &'static [u8] {
    // SAFETY: the caller's range.
    unsafe { std::slice::from_raw_parts(at as *const u8, n) }
}

unsafe extern "C" fn ctor_entered(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let regs = unsafe { &*regs };
    let base = BASE.load(Ordering::Relaxed);
    let rec = Record {
        at: regs.rcx as usize,
        ms: now_ms(),
        caller_rva: (regs.ret as usize).wrapping_sub(base),
    };
    let _ = std::panic::catch_unwind(|| {
        let mut r = RECORDS.lock().unwrap_or_else(|e| e.into_inner());
        if !push_record(&mut r, rec) {
            DROPPED_RECORDS.fetch_add(1, Ordering::Relaxed);
        }
    });
}

unsafe extern "C" fn dtor_entered(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let at = unsafe { (*regs).rcx } as usize;
    let _ = std::panic::catch_unwind(|| {
        RECORDS.lock().unwrap_or_else(|e| e.into_inner()).retain(|r| r.at != at);
    });
}

/// Adds `rec` (replacing a record of the same address); `false` when full.
fn push_record(list: &mut Vec<Record>, rec: Record) -> bool {
    if let Some(r) = list.iter_mut().find(|r| r.at == rec.at) {
        *r = rec;
        return true;
    }
    if list.len() >= MAX_RECORDS {
        return false;
    }
    list.push(rec);
    true
}

fn in_play(base: usize) -> bool {
    if crate::mouselook::map_active() {
        return false;
    }
    // SAFETY: `.data` globals of build 1.0.2.1.
    unsafe {
        *((base + UI_FRONTEND_ACTIVE) as *const u8) == 0
            && *((base + USER_PAUSE) as *const u8) == 0
            && *((base + MENU_PAUSE) as *const u8) == 0
            && *((base + SYS_PAUSE) as *const u8) == 0
            && ((base + LOCAL_PLAYER) as *const u64).read_unaligned() != 0
    }
}

/// Called from a frequent poll that runs while the title plays (the pad
/// poll); returns at once unless a pass is due. `BASE` is only set by a
/// completed `install_for`, so without `LARP_SIREN_LIGHTS` (or on another
/// build) this is one atomic load and a return.
pub fn poll() {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let now = now_ms();
    if now < NEXT_PASS_MS.load(Ordering::Relaxed) {
        return;
    }
    if PASS_BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        if in_play(base) {
            NEXT_PASS_MS.store(now + PASS_EVERY_MS, Ordering::Relaxed);
            let first = match FIRST_IN_WORLD_MS.load(Ordering::Relaxed) {
                0 => {
                    FIRST_IN_WORLD_MS.store(now, Ordering::Relaxed);
                    now
                }
                t => t,
            };
            pass(base, now.saturating_sub(first));
        } else {
            NEXT_PASS_MS.store(now + 1_000, Ordering::Relaxed);
        }
    });
    PASS_BUSY.store(false, Ordering::Release);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Static,
    Recorded { caller_rva: usize, ms: u64 },
}

fn pass(base: usize, in_world_ms: u64) {
    let records = RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !WORLD_LOGGED.swap(true, Ordering::Relaxed) {
        let callers: Vec<String> = records.iter().take(16).map(|r| format!("{:#x}@{}ms", r.caller_rva, r.ms)).collect();
        tracing::info!(
            recorded = records.len(),
            dropped = DROPPED_RECORDS.load(Ordering::Relaxed),
            callers = %callers.join(","),
            "siren lights: in the world, containers the title constructed so far"
        );
    }
    let mut candidates = vec![(base + STATIC_INSTANCE, Source::Static)];
    for r in &records {
        if r.at != base + STATIC_INSTANCE {
            candidates.push((r.at, Source::Recorded { caller_rva: r.caller_rva, ms: r.ms }));
        }
    }
    let mut failures: Vec<String> = Vec::new();
    let mut any_valid = false;
    let factor = factor();
    for (at, source) in candidates {
        match read_container(base, at) {
            Err(why) => failures.push(format!("{at:#x} ({source:?}): {why}")),
            Ok(c) if c.settings.is_empty() => failures.push(format!("{at:#x} ({source:?}): empty")),
            Ok(c) => {
                any_valid = true;
                if !VALIDATED_LOGGED.swap(true, Ordering::Relaxed) {
                    log_stats(at, source, &c);
                }
                if factor > 1.0 {
                    apply(at, source, &c, factor);
                }
            }
        }
    }
    if !any_valid && in_world_ms >= WARN_AFTER_MS && !WARNED.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            checked = %failures.join("; "),
            "siren lights: no filled siren settings container validated after 60 s in the world, nothing is scaled"
        );
    }
}

/// A validated container: the array's address and each element's bytes.
#[derive(Debug)]
struct Container {
    array: usize,
    settings: Vec<Vec<u8>>,
}

fn ptr_ok(at: usize) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 7) == 0
}

/// Whether `at..at + len` is committed memory we may read (and, with
/// `write`, write).
fn mapped(at: usize, len: usize, write: bool) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_GUARD,
        PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, VirtualQuery,
    };
    let Some(end) = at.checked_add(len) else { return false };
    let mut cur = at;
    while cur < end {
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is plain data that VirtualQuery fills.
        let got = unsafe { VirtualQuery(cur as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
        if got == 0 || info.State != MEM_COMMIT || info.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0 {
            return false;
        }
        let p = info.Protect & 0xff;
        let ok = if write {
            p == PAGE_READWRITE || p == PAGE_EXECUTE_READWRITE
        } else {
            matches!(p, PAGE_READONLY | PAGE_READWRITE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE)
        };
        if !ok {
            return false;
        }
        let region_end = (info.BaseAddress as usize).saturating_add(info.RegionSize);
        if region_end <= cur {
            return false;
        }
        cur = region_end;
    }
    true
}

/// Reads and checks the container at `at` (its header must be mapped).
fn read_container(base: usize, at: usize) -> Result<Container, String> {
    if !ptr_ok(at) || !mapped(at, 0xe8, false) {
        return Err("object not mapped".into());
    }
    // SAFETY: `at..at + 0xe8` is committed and readable.
    let (vtable, array, count, cap) = unsafe {
        (
            (at as *const usize).read_unaligned(),
            ((at + SIRENS_ARRAY_OFF) as *const usize).read_unaligned(),
            ((at + SIRENS_ARRAY_OFF + 8) as *const u16).read_unaligned(),
            ((at + SIRENS_ARRAY_OFF + 10) as *const u16).read_unaligned(),
        )
    };
    check_header(vtable, base + VTABLE, array, count, cap).map_err(str::to_string)?;
    if count == 0 {
        return Ok(Container { array, settings: Vec::new() });
    }
    let len = usize::from(count) * SETTINGS_SIZE;
    if !mapped(array, len, false) {
        return Err("array not mapped".into());
    }
    let mut settings = Vec::with_capacity(usize::from(count));
    for i in 0..usize::from(count) {
        // SAFETY: inside the mapped array.
        let bytes = unsafe { bytes_at(array + i * SETTINGS_SIZE, SETTINGS_SIZE) }.to_vec();
        check_settings(&bytes).map_err(|why| format!("settings {i}: {why}"))?;
        settings.push(bytes);
    }
    Ok(Container { array, settings })
}

fn check_header(vtable: usize, want_vtable: usize, array: usize, count: u16, cap: u16) -> Result<(), &'static str> {
    if vtable != want_vtable {
        return Err("vtable differs");
    }
    if count == 0 && cap == 0 && array == 0 {
        return Ok(());
    }
    if !ptr_ok(array) {
        return Err("array pointer implausible");
    }
    if usize::from(count) > MAX_SETTINGS {
        return Err("count over 1024");
    }
    if cap < count {
        return Err("capacity below count");
    }
    Ok(())
}

fn f32_at(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes(b[off..off + 4].try_into().unwrap())
}

fn in_range(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && v >= lo && v <= hi
}

/// Checks one `sirenSettings` (0x5e8 bytes).
fn check_settings(b: &[u8]) -> Result<(), &'static str> {
    if b.len() != SETTINGS_SIZE {
        return Err("size");
    }
    if !in_range(f32_at(b, 0x04), 0.0, 1000.0) {
        return Err("timeMultiplier");
    }
    if !in_range(f32_at(b, 0x08), 0.0, 10_000.0) || !in_range(f32_at(b, 0x0c), 0.0, 10_000.0) {
        return Err("falloff");
    }
    if !in_range(f32_at(b, 0x10), 0.0, 360.0) || !in_range(f32_at(b, 0x14), 0.0, 360.0) {
        return Err("cone angles");
    }
    if b[USE_REAL_LIGHTS_OFF] > 1 {
        return Err("useRealLights not a bool");
    }
    let name = usize::from_le_bytes(b[NAME_OFF..NAME_OFF + 8].try_into().unwrap());
    if name != 0 && !(name >= 0x1_0000 && (name >> 47) == 0) {
        return Err("name pointer implausible");
    }
    for l in 0..LIGHTS {
        let e = &b[LIGHTS_OFF + l * LIGHT_SIZE..LIGHTS_OFF + (l + 1) * LIGHT_SIZE];
        if BOOLS.clone().any(|o| e[o] > 1) {
            return Err("light bools not 0/1");
        }
        if !in_range(f32_at(e, INTENSITY), 0.0, 1.0e5) {
            return Err("light intensity");
        }
        if !in_range(f32_at(e, CORONA_INTENSITY), 0.0, 1.0e5) || !in_range(f32_at(e, CORONA_INTENSITY + 4), 0.0, 1.0e5) {
            return Err("corona");
        }
    }
    Ok(())
}

#[derive(Debug, Default, PartialEq)]
struct Stats {
    lit: usize,
    min_i: f32,
    max_i: f32,
    mean_i: f32,
    min_c: f32,
    max_c: f32,
}

fn stats(settings: &[Vec<u8>]) -> Stats {
    let mut s = Stats { min_i: f32::MAX, min_c: f32::MAX, ..Default::default() };
    let mut sum = 0.0f64;
    for b in settings {
        for l in 0..LIGHTS {
            let e = &b[LIGHTS_OFF + l * LIGHT_SIZE..LIGHTS_OFF + (l + 1) * LIGHT_SIZE];
            if e[LIGHT_FLAG] != 1 {
                continue;
            }
            let (i, c) = (f32_at(e, INTENSITY), f32_at(e, CORONA_INTENSITY));
            s.lit += 1;
            sum += f64::from(i);
            s.min_i = s.min_i.min(i);
            s.max_i = s.max_i.max(i);
            s.min_c = s.min_c.min(c);
            s.max_c = s.max_c.max(c);
        }
    }
    if s.lit == 0 {
        return Stats::default();
    }
    s.mean_i = (sum / s.lit as f64) as f32;
    s
}

fn log_stats(at: usize, source: Source, c: &Container) {
    let s = stats(&c.settings);
    let ids: Vec<u8> = c.settings.iter().take(8).map(|b| b[0]).collect();
    tracing::info!(
        container = format_args!("{at:#x}"),
        source = ?source,
        array = format_args!("{:#x}", c.array),
        count = c.settings.len(),
        lights = c.settings.len() * LIGHTS,
        with_light = s.lit,
        intensity_min = s.min_i,
        intensity_max = s.max_i,
        intensity_mean = s.mean_i,
        corona_min = s.min_c,
        corona_max = s.max_c,
        first_ids = ?ids,
        "siren lights: siren settings container validated"
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Field {
    Intensity,
    Corona,
}

/// (settings id, occurrence of that id in its array, light index, field).
type Key = (u8, u16, u8, Field);

/// What was there and what was written, per key (f32 bits).
#[derive(Default)]
struct SideTable {
    seen: HashMap<Key, (u32, u32)>,
}

impl SideTable {
    /// The value to write for `current` under `key`, or `None` to leave it:
    /// a value equal to what was written stays; anything else is a new
    /// original, scaled by `factor` and remembered.
    fn scale(&mut self, key: Key, current: f32, factor: f32) -> Option<f32> {
        if factor <= 1.0 || !current.is_finite() {
            return None;
        }
        if let Some(&(_, written)) = self.seen.get(&key)
            && written == current.to_bits()
        {
            return None;
        }
        let new = current * factor;
        self.seen.insert(key, (current.to_bits(), new.to_bits()));
        (new.to_bits() != current.to_bits()).then_some(new)
    }
}

/// The writes one pass makes in `settings`: (element, light, field, value).
fn plan(table: &mut SideTable, settings: &[Vec<u8>], factor: f32) -> Vec<(usize, usize, Field, f32)> {
    let corona_factor = factor.sqrt();
    let mut seen_ids: HashMap<u8, u16> = HashMap::new();
    let mut out = Vec::new();
    for (i, b) in settings.iter().enumerate() {
        let n = seen_ids.entry(b[0]).or_insert(0);
        let occurrence = *n;
        *n += 1;
        for l in 0..LIGHTS {
            let e = &b[LIGHTS_OFF + l * LIGHT_SIZE..LIGHTS_OFF + (l + 1) * LIGHT_SIZE];
            if e[LIGHT_FLAG] != 1 {
                continue;
            }
            let key = |f| (b[0], occurrence, l as u8, f);
            if let Some(v) = table.scale(key(Field::Intensity), f32_at(e, INTENSITY), factor) {
                out.push((i, l, Field::Intensity, v));
            }
            if let Some(v) = table.scale(key(Field::Corona), f32_at(e, CORONA_INTENSITY), corona_factor) {
                out.push((i, l, Field::Corona, v));
            }
        }
    }
    out
}

fn apply(at: usize, source: Source, c: &Container, factor: f32) {
    let mut table = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let writes = plan(&mut table, &c.settings, factor);
    if writes.is_empty() {
        return;
    }
    if !mapped(c.array, c.settings.len() * SETTINGS_SIZE, true) {
        tracing::warn!(container = format_args!("{at:#x}"), "siren lights: siren settings array is not writable, nothing is scaled");
        return;
    }
    let (mut lights, mut coronas) = (0usize, 0usize);
    for &(i, l, field, v) in &writes {
        let off = match field {
            Field::Intensity => {
                lights += 1;
                INTENSITY
            }
            Field::Corona => {
                coronas += 1;
                CORONA_INTENSITY
            }
        };
        let addr = c.array + i * SETTINGS_SIZE + LIGHTS_OFF + l * LIGHT_SIZE + off;
        // SAFETY: inside the validated, writable array of this pass.
        unsafe { (addr as *mut f32).write_unaligned(v) };
    }
    tracing::info!(
        container = format_args!("{at:#x}"),
        source = ?source,
        settings = c.settings.len(),
        lights,
        coronas,
        factor,
        corona_factor = factor.sqrt(),
        "siren lights: siren light intensities scaled"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(id: u8, lit: &[(usize, f32, f32)]) -> Vec<u8> {
        let mut b = vec![0u8; SETTINGS_SIZE];
        b[0] = id;
        b[0x04..0x08].copy_from_slice(&1.0f32.to_le_bytes());
        b[0x08..0x0c].copy_from_slice(&50.0f32.to_le_bytes());
        b[0x0c..0x10].copy_from_slice(&8.0f32.to_le_bytes());
        b[0x10..0x14].copy_from_slice(&30.0f32.to_le_bytes());
        b[0x14..0x18].copy_from_slice(&60.0f32.to_le_bytes());
        for l in 0..LIGHTS {
            let e = LIGHTS_OFF + l * LIGHT_SIZE;
            b[e + INTENSITY..e + INTENSITY + 4].copy_from_slice(&0.5f32.to_le_bytes());
        }
        for &(l, i, c) in lit {
            let e = LIGHTS_OFF + l * LIGHT_SIZE;
            b[e + LIGHT_FLAG] = 1;
            b[e + INTENSITY..e + INTENSITY + 4].copy_from_slice(&i.to_le_bytes());
            b[e + CORONA_INTENSITY..e + CORONA_INTENSITY + 4].copy_from_slice(&c.to_le_bytes());
        }
        b
    }

    fn apply_to(buf: &mut [Vec<u8>], writes: &[(usize, usize, Field, f32)]) {
        for &(i, l, f, v) in writes {
            let off = LIGHTS_OFF + l * LIGHT_SIZE + if f == Field::Intensity { INTENSITY } else { CORONA_INTENSITY };
            buf[i][off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    #[test]
    fn sirens_factor_parses_and_clamps() {
        assert_eq!(parse_factor(None), None);
        assert_eq!(parse_factor(Some("")), None);
        assert_eq!(parse_factor(Some("abc")), None);
        assert_eq!(parse_factor(Some("1")), None);
        assert_eq!(parse_factor(Some("0.5")), None);
        assert_eq!(parse_factor(Some("NaN")), None);
        assert_eq!(parse_factor(Some(" 2 ")), Some(2.0));
        assert_eq!(parse_factor(Some("9")), Some(3.0));
        assert_eq!(parse_factor(Some("inf")), None);
    }

    #[test]
    fn sirens_requested_only_when_set() {
        assert!(!requested(None));
        assert!(!requested(Some("")));
        assert!(!requested(Some("  ")));
        assert!(requested(Some("1")));
        assert!(requested(Some("1.0")));
        assert!(requested(Some("2")));
        assert!(requested(Some("abc")));
    }

    #[test]
    fn sirens_header_checks() {
        let vt = 0x1_4650_3170;
        assert_eq!(check_header(vt, vt, 0, 0, 0), Ok(()));
        assert_eq!(check_header(vt + 8, vt, 0x10_0000, 1, 1), Err("vtable differs"));
        assert_eq!(check_header(vt, vt, 0x10_0004, 1, 1), Err("array pointer implausible"));
        assert_eq!(check_header(vt, vt, 0x10_0000, 2, 1), Err("capacity below count"));
        assert_eq!(check_header(vt, vt, 0x10_0000, 2000, 2000), Err("count over 1024"));
        assert_eq!(check_header(vt, vt, 0x10_0000, 3, 4), Ok(()));
    }

    #[test]
    fn sirens_settings_checks() {
        let good = settings(7, &[(0, 2.0, 1.5)]);
        assert_eq!(check_settings(&good), Ok(()));
        let mut bad = good.clone();
        bad[LIGHTS_OFF + 3 * LIGHT_SIZE + 0x46] = 2;
        assert_eq!(check_settings(&bad), Err("light bools not 0/1"));
        let mut bad = good.clone();
        bad[0x10..0x14].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(check_settings(&bad), Err("cone angles"));
        let mut bad = good.clone();
        bad[NAME_OFF + 7] = 0xff;
        assert_eq!(check_settings(&bad), Err("name pointer implausible"));
        let s = stats(&[good, settings(9, &[(1, 4.0, 0.5), (2, 1.0, 3.0)])]);
        assert_eq!(s.lit, 3);
        assert_eq!((s.min_i, s.max_i, s.min_c, s.max_c), (1.0, 4.0, 0.5, 3.0));
        assert!((s.mean_i - 7.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn sirens_container_in_a_buffer_validates() {
        let mut array = vec![0u64; 2 * SETTINGS_SIZE / 8];
        let bytes = unsafe { std::slice::from_raw_parts_mut(array.as_mut_ptr().cast::<u8>(), 2 * SETTINGS_SIZE) };
        bytes[..SETTINGS_SIZE].copy_from_slice(&settings(1, &[(0, 2.0, 1.0)]));
        bytes[SETTINGS_SIZE..].copy_from_slice(&settings(2, &[(5, 3.0, 1.0)]));
        let mut obj = vec![0u64; 0xe8 / 8];
        let fake_base = 0x1000usize;
        obj[0] = (fake_base + VTABLE) as u64;
        obj[SIRENS_ARRAY_OFF / 8] = array.as_ptr() as u64;
        obj[SIRENS_ARRAY_OFF / 8 + 1] = 2 | (4 << 16);
        let c = read_container(fake_base, obj.as_ptr() as usize).expect("validates");
        assert_eq!(c.settings.len(), 2);
        assert_eq!(c.settings[1][0], 2);
        obj[0] = 0;
        assert_eq!(read_container(fake_base, obj.as_ptr() as usize).err().as_deref(), Some("vtable differs"));
        obj[0] = (fake_base + VTABLE) as u64;
        bytes[LIGHTS_OFF + LIGHT_FLAG - 1] = 5;
        assert!(read_container(fake_base, obj.as_ptr() as usize).unwrap_err().contains("settings 0"));
    }

    #[test]
    fn sirens_scaling_is_idempotent_and_follows_reloads() {
        let mut t = SideTable::default();
        let mut s = vec![settings(3, &[(0, 2.0, 4.0)]), settings(3, &[(1, 1.0, 1.0)])];
        let w = plan(&mut t, &s, 2.25);
        // Only lit entries: two lights, two coronas; corona by sqrt(factor).
        assert_eq!(w.len(), 4);
        apply_to(&mut s, &w);
        let e0 = LIGHTS_OFF;
        assert_eq!(f32_at(&s[0], e0 + INTENSITY), 4.5);
        assert_eq!(f32_at(&s[0], e0 + CORONA_INTENSITY), 6.0);
        // Unlit light 2 keeps its 0.5.
        assert_eq!(f32_at(&s[0], LIGHTS_OFF + 2 * LIGHT_SIZE + INTENSITY), 0.5);
        // A second pass changes nothing.
        assert!(plan(&mut t, &s, 2.25).is_empty());
        // The array moved (copied as is): same keys, values are what we wrote.
        let moved = s.clone();
        assert!(plan(&mut t, &moved, 2.25).is_empty());
        // A reload puts original values back: scaled once more, not compounded.
        let mut reloaded = vec![settings(3, &[(0, 2.0, 4.0)]), settings(3, &[(1, 1.0, 1.0)])];
        let w = plan(&mut t, &reloaded, 2.25);
        assert_eq!(w.len(), 4);
        apply_to(&mut reloaded, &w);
        assert_eq!(f32_at(&reloaded[0], e0 + INTENSITY), 4.5);
        assert!(plan(&mut t, &reloaded, 2.25).is_empty());
        // Factor 1 writes nothing.
        let mut t1 = SideTable::default();
        assert!(plan(&mut t1, &[settings(1, &[(0, 2.0, 1.0)])], 1.0).is_empty());
    }

    #[test]
    fn sirens_records_cap_and_replace() {
        let mut v = Vec::new();
        for i in 0..MAX_RECORDS {
            assert!(push_record(&mut v, Record { at: 0x1000 + i * 8, ms: 1, caller_rva: 0 }));
        }
        assert!(!push_record(&mut v, Record { at: 0x9_0000, ms: 1, caller_rva: 0 }));
        assert!(push_record(&mut v, Record { at: 0x1000, ms: 9, caller_rva: 4 }));
        assert_eq!(v.len(), MAX_RECORDS);
        assert_eq!(v[0].ms, 9);
    }
}
