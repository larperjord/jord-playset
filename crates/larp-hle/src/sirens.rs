//! Emergency light bars light their surroundings more strongly
//! (`LARP_SIREN_LIGHTS=<factor>`, 1.0 to 3.0), build 1.0.2.1 (`b99f876b`,
//! RVAs from the preferred base `0x140000000`).
//!
//! The title's siren settings are carcols-style parsed metadata,
//! `sirenSettings` of 0x5e8 bytes each (the parser structure at RVA
//! `0x6bb8540`, its member offset tables beside it): `id` (u8) at `+0x00`,
//! `timeMultiplier`, `lightFalloffMax`, `lightFalloffExponent`, the inner
//! and outer cone angles and `lightOffset` (f32) from `+0x04` to `+0x18`,
//! `textureName` (hash) at `+0x1c`, `sequencerBpm` (u32) at `+0x20`, the
//! head/tail light sequencers (u32) at `+0x24..+0x30`, their multiples (u8)
//! at `+0x34..+0x37`, `useRealLights` (bool) at `+0x38`, twenty siren lights
//! of 0x48 bytes from `+0x3c` (a fixed array whose count, a u32, follows it
//! at `+0x5dc`), the name (`ConstString`) at `+0x5e0`. One siren light:
//! `rotation` and `flashiness` at `+0x00` and `+0x14` (each `delta`,
//! `start`, `speed` f32, `sequencer` u32, `multiples` u8, `direction` and
//! `syncToBpm` bools at `+0x00..+0x12`), the corona at `+0x28` (`intensity`,
//! `size`, `pull` f32, `faceCamera` bool), `color` (u32) at `+0x38`,
//! `intensity` (f32) at `+0x3c`, `lightGroup` and `scaleFactor` (u8) at
//! `+0x40`/`+0x41`, the bools `scale`/`rotate`/`flash`/`light`/`spotLight`/
//! `castShadows` at `+0x42..=+0x47` (`light` set: the entry casts a real
//! light).
//!
//! Where the loaded records live is not known from the executable: the
//! carcols container class (vtable `0x146503170`) and its only (static)
//! instance are unused and always empty, and with the `sirenSettings`
//! constructor (`0x14375f270`) and both parser factories hooked from start,
//! a run that reached the world saw no `sirenSettings` constructed. So the
//! loader places these records without their constructor (most likely the
//! binary metadata loader, in bulk), presumably as an array of records
//! 0x5e8 apart. This module finds that array by its shape:
//!
//! 1. 20 s in the world (again at 60 s and 180 s until found), one scan on
//!    a background thread of low priority walks the committed, read-write
//!    private and mapped memory (not the title's image, no image, guard,
//!    uncached or write-combined pages, not its own scratch memory), and of
//!    that only the pages in the working set (`QueryWorkingSetEx`), so that
//!    the scan pages nothing in and commits nothing on a machine short of
//!    RAM. Bytes are copied 1 MiB at a time through the kernel
//!    (`ReadProcessMemory` of our own process), which fails instead of
//!    faulting on memory freed meanwhile. Bounded: 8 GiB read, 45 s, a
//!    region read slower than 50 MB/s is left. The cost is logged.
//! 2. Candidates first (a light count of 1..=20 at `+0x5dc` from an
//!    8-aligned address, a plausible name pointer, a bool `useRealLights`,
//!    a sane `timeMultiplier`), then every field the parser declares is
//!    checked (floats finite, in range and not denormal, bools 0/1, small
//!    counts small, at least one light coloured), then records are grouped
//!    into runs 0x5e8 apart; a run of two or more is extended record by
//!    record both ways (those reads may page in a few pages). Each run is
//!    logged: address, records, lit records and lights, intensity
//!    min/max/mean, distinct ids.
//! 3. When the runs with a lit light all hold the same records (one array,
//!    or copies of it), lit lights of each are scaled: `intensity` by the
//!    factor, the corona intensity by its square root. A side table keyed by
//!    (array address, record, light, field) holds what was there and what
//!    was written, so a rescan never compounds and the originals are kept;
//!    each record is read again just before its writes and left alone if a
//!    byte differs from what was validated. Several different arrays: none
//!    is scaled and all are logged (`LARP_SIREN_LIGHTS_ALL_ARRAYS=1` scales
//!    every one of them instead).
//!
//! Vehicles: a carvariations entry holds only a u8 siren settings id
//! (`+0x6a`), and no per-vehicle copy of a `sirenSettings` (a 0x5e8 copy
//! from such an array) was found in the code, so vehicles most likely read
//! the shared records live and the scaling reaches vehicles already
//! spawned. Not proven: if the title copied a record per vehicle at spawn,
//! only vehicles created after the scaling would change (the log says so).
//!
//! Without `LARP_SIREN_LIGHTS` (unset or empty) the module is inert: nothing
//! is scanned, nothing is logged, and `poll` returns after one atomic load.
//! Any set value, `1` or `1.0` included, scans and reports; only a factor
//! above 1.0 also writes. Nothing of the title is hooked.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// The `sirenSettings` constructor's first bytes: only compared, to confirm
/// the build's layout (`push rsi; push rdi; sub rsp, 0x28; xor edi, edi;
/// mov rsi, rcx; mov ..`).
const SETTINGS_CTOR: usize = 0x0375_f270;
const SETTINGS_CTOR_BYTES: [u8; 12] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x31, 0xff, 0x48, 0x89, 0xce, 0x89];

// One `sirenSettings`.
const SETTINGS_SIZE: usize = 0x5e8;
const TIME_MULTIPLIER: usize = 0x04;
const FALLOFF_MAX: usize = 0x08;
const FALLOFF_EXPONENT: usize = 0x0c;
const INNER_CONE: usize = 0x10;
const OUTER_CONE: usize = 0x14;
const LIGHT_OFFSET: usize = 0x18;
const SEQUENCER_BPM: usize = 0x20;
const MULTIPLES: std::ops::Range<usize> = 0x34..0x38;
const USE_REAL_LIGHTS_OFF: usize = 0x38;
const LIGHTS_OFF: usize = 0x3c;
const LIGHT_SIZE: usize = 0x48;
const LIGHTS: usize = 20;
/// The count (u32) of the fixed array of 20 lights.
const LIGHT_COUNT_OFF: usize = 0x5dc;
const NAME_OFF: usize = 0x5e0;

// One siren light.
const ROTATION: usize = 0x00;
const FLASHINESS: usize = 0x14;
/// `rotation`/`flashiness`: delta, start, speed (f32), sequencer (u32),
/// multiples (u8), direction, syncToBpm (bools).
const MOTION_SIZE: usize = 0x14;
const CORONA_INTENSITY: usize = 0x28;
const CORONA_SIZE: usize = 0x2c;
const CORONA_PULL: usize = 0x30;
const CORONA_FACE_CAMERA: usize = 0x34;
const COLOR: usize = 0x38;
const INTENSITY: usize = 0x3c;
const LIGHT_GROUP: usize = 0x40;
const BOOLS: std::ops::RangeInclusive<usize> = 0x42..=0x47;
const LIGHT_FLAG: usize = 0x45;
/// Bounds of the u8 counts (multiples, lightGroup) real data keeps small.
const MAX_SMALL: u8 = 64;

/// Same pause/frontend globals `crate::vehicle` reads for "in play".
const UI_FRONTEND_ACTIVE: usize = 0x0984_8c01;
const USER_PAUSE: usize = 0x0abb_e2e0;
const MENU_PAUSE: usize = 0x0abb_e2e1;
const SYS_PAUSE: usize = 0x0744_6278;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;

/// When scans start, in ms since the player was first in the world.
const SCAN_AT_MS: [u64; 3] = [20_000, 60_000, 180_000];
const POLL_EVERY_MS: u64 = 1_000;
/// Records are aligned to this (the array's 8-byte alignment).
const ALIGN: usize = 8;
const PAGE: usize = 4096;
/// Bytes copied and searched at once (plus one record of overlap).
const CHUNK: usize = 1 << 20;
/// Snapshots of the runs found (in the scratch reservation).
const SNAPSHOT_CAP: usize = 4 << 20;
const MAX_SCAN_BYTES: u64 = 8 << 30;
const MAX_SCAN: Duration = Duration::from_secs(45);
/// A region read slower than this (after `SLOW_AFTER` bytes) is left:
/// device memory, uncached.
const SLOW_BYTES_PER_SEC: u64 = 50 << 20;
const SLOW_AFTER: u64 = 16 << 20;
/// A short sleep after this many chunks.
const SLEEP_EVERY: usize = 16;
/// Valid records' addresses kept.
const MAX_ADDRS: usize = 1 << 16;
/// A run needs this many records.
const MIN_RUN: usize = 2;
/// Records a run is extended by, each way.
const MAX_EXTEND: usize = 1024;
/// Records that failed a check between two runs of one array.
const MAX_GAP: usize = 4;
const RUNS_LOGGED: usize = 16;
const LOWEST: usize = 0x1_0000;
const HIGHEST: usize = 1 << 47;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The title's image, `[BASE, BASE + IMAGE_LEN)`, is not scanned.
static IMAGE_LEN: AtomicUsize = AtomicUsize::new(0);
/// The factor as f32 bits; 1.0 writes nothing.
static FACTOR: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// `LARP_SIREN_LIGHTS_ALL_ARRAYS`: several different arrays are all scaled.
static ALL_ARRAYS: AtomicBool = AtomicBool::new(false);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static NEXT_POLL_MS: AtomicU64 = AtomicU64::new(0);
static FIRST_IN_WORLD_MS: AtomicU64 = AtomicU64::new(0);
/// Scans started so far.
static ATTEMPT: AtomicUsize = AtomicUsize::new(0);
static SCAN_BUSY: AtomicBool = AtomicBool::new(false);
/// Found (or out of attempts): no more scans.
static DONE: AtomicBool = AtomicBool::new(false);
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

/// Whether a variable asks for something at all: set and not empty (any
/// value, `1` or `1.0` included).
fn requested(raw: Option<&str>) -> bool {
    raw.is_some_and(|r| !r.trim().is_empty())
}

fn factor() -> f32 {
    f32::from_bits(FACTOR.load(Ordering::Relaxed))
}

/// Arms the scan (and, with `LARP_SIREN_LIGHTS` above 1.0, the scaling) on
/// build 1.0.2.1. Call before the title runs. Does nothing at all (no log
/// line) while `LARP_SIREN_LIGHTS` is unset or empty.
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
    // SAFETY: the mapped image of build 1.0.2.1; a `.text` read of fixed length.
    let shape_ok = unsafe { bytes_at(base + SETTINGS_CTOR, SETTINGS_CTOR_BYTES.len()) == SETTINGS_CTOR_BYTES };
    if !shape_ok {
        tracing::warn!("siren lights: the sirenSettings code is not this build's shape, the scan stays off");
        return;
    }
    let all = requested(std::env::var("LARP_SIREN_LIGHTS_ALL_ARRAYS").ok().as_deref());
    ALL_ARRAYS.store(all, Ordering::Relaxed);
    IMAGE_LEN.store(image_len(base), Ordering::Relaxed);
    LazyLock::force(&START);
    if let Some(f) = factor {
        FACTOR.store(f.to_bits(), Ordering::Relaxed);
    }
    BASE.store(base, Ordering::Release);
    tracing::info!(
        factor = factor.unwrap_or(1.0),
        writes = factor.is_some(),
        all_arrays = all,
        "siren lights: memory scan armed (20 s, 60 s and 180 s in the world until found, on a background thread)"
    );
}

/// # Safety
/// `at..at + n` is mapped.
unsafe fn bytes_at(at: usize, n: usize) -> &'static [u8] {
    // SAFETY: the caller's range.
    unsafe { std::slice::from_raw_parts(at as *const u8, n) }
}

/// `SizeOfImage` of the image at `base` (its headers read through the
/// kernel), 0 if they cannot be read.
fn image_len(base: usize) -> usize {
    let mut dos = [0u8; 0x40];
    if !read_into(base, &mut dos) || dos[..2] != *b"MZ" {
        return 0;
    }
    let lfanew = u32_at(&dos, 0x3c) as usize;
    let mut nt = [0u8; 0x54];
    if lfanew > 0x1000 || !read_into(base + lfanew, &mut nt) || nt[..4] != *b"PE\0\0" {
        return 0;
    }
    u32_at(&nt, 0x50) as usize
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
/// poll); returns at once unless a check is due (once a second), and only
/// starts a scan thread, never scans here. `BASE` is only set by a
/// completed `install_for`, so without `LARP_SIREN_LIGHTS` (or on another
/// build) this is one atomic load and a return.
pub fn poll() {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let now = now_ms();
    if now < NEXT_POLL_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_POLL_MS.store(now + POLL_EVERY_MS, Ordering::Relaxed);
    if DONE.load(Ordering::Relaxed) || SCAN_BUSY.load(Ordering::Relaxed) {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        if !in_play(base) {
            return;
        }
        let first = match FIRST_IN_WORLD_MS.load(Ordering::Relaxed) {
            0 => {
                FIRST_IN_WORLD_MS.store(now, Ordering::Relaxed);
                now
            }
            t => t,
        };
        let attempt = ATTEMPT.load(Ordering::Relaxed);
        let Some(&due) = SCAN_AT_MS.get(attempt) else {
            DONE.store(true, Ordering::Relaxed);
            return;
        };
        if now.saturating_sub(first) < due || SCAN_BUSY.swap(true, Ordering::Acquire) {
            return;
        }
        ATTEMPT.store(attempt + 1, Ordering::Relaxed);
        let number = attempt + 1;
        let spawned = std::thread::Builder::new().name("larp-siren-scan".into()).spawn(move || {
            let found = std::panic::catch_unwind(|| scan_attempt(base, number, factor())).unwrap_or(false);
            if found || number >= SCAN_AT_MS.len() {
                DONE.store(true, Ordering::Relaxed);
            }
            SCAN_BUSY.store(false, Ordering::Release);
        });
        if let Err(e) = spawned {
            DONE.store(true, Ordering::Relaxed);
            SCAN_BUSY.store(false, Ordering::Release);
            tracing::warn!(error = %e, "siren lights: scan thread not started, nothing is scanned");
        }
    });
}

fn ptr_ok(at: usize) -> bool {
    at >= LOWEST && (at >> 47) == 0 && (at & 7) == 0
}

/// Copies `buf.len()` bytes from `at` through the kernel: `false` (and
/// nothing to trust in `buf`) where any of it cannot be read, instead of a
/// fault.
fn read_into(at: usize, buf: &mut [u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if buf.is_empty() {
        return true;
    }
    let mut done = 0usize;
    // SAFETY: our own process; the kernel checks the source and writes at
    // most `buf.len()` bytes into `buf`.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), buf.len(), &mut done) };
    ok != 0 && done == buf.len()
}

/// Writes one f32 at `at` through the kernel: `false` instead of a fault
/// where the page is gone. Only called on memory just found committed and
/// read-write.
fn write_f32(at: usize, v: f32) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let bytes = v.to_le_bytes();
    let mut done = 0usize;
    // SAFETY: our own process; four bytes from a local.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, bytes.as_ptr().cast(), 4, &mut done) };
    ok != 0 && done == 4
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
        let mut info = MEMORY_BASIC_INFORMATION::default();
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

/// Whether a region (`VirtualQuery`'s state, type and protection) is
/// scanned: committed, private or a mapped view (never an image),
/// read-write, and not a guard, uncached or write-combined page.
fn eligible(state: u32, kind: u32, protect: u32) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEM_PRIVATE, PAGE_GUARD, PAGE_NOCACHE, PAGE_READWRITE, PAGE_WRITECOMBINE,
    };
    state == MEM_COMMIT
        && (kind == MEM_PRIVATE || kind == MEM_MAPPED)
        && protect & 0xff == PAGE_READWRITE
        && protect & (PAGE_GUARD | PAGE_NOCACHE | PAGE_WRITECOMBINE) == 0
}

/// A private reservation of our own for the scan's copies (the chunk being
/// searched, the runs' snapshots): the walk leaves it out, and releasing it
/// leaves no copy of title records anywhere a later scan would find one.
struct Scratch {
    at: *mut u8,
    len: usize,
}

impl Scratch {
    fn new(len: usize) -> Option<Scratch> {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        // SAFETY: a fresh reservation at an address of the system's choice.
        let at = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
        (!at.is_null()).then_some(Scratch { at: at.cast(), len })
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: our committed read-write reservation of `len` bytes, borrowed mutably.
        unsafe { std::slice::from_raw_parts_mut(self.at, self.len) }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
        // SAFETY: the base of our own reservation, released once.
        unsafe { VirtualFree(self.at.cast(), 0, MEM_RELEASE) };
    }
}

fn u32_at(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(b[off..off + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(b[off..off + 8].try_into().unwrap())
}

fn f32_at(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes(b[off..off + 4].try_into().unwrap())
}

/// Finite, in `lo..=hi`, and zero or not tiny: integers and pointers read
/// as floats are mostly denormal or tiny.
fn sane(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v) && (v == 0.0 || v.abs() >= 1.0e-6)
}

fn name_ok(name: u64) -> bool {
    name == 0 || (name >= LOWEST as u64 && (name >> 47) == 0)
}

/// The record's light count, at most 20.
fn light_count(b: &[u8]) -> usize {
    (u32_at(b, LIGHT_COUNT_OFF) as usize).min(LIGHTS)
}

/// The record's lights in use (the first `count` of the fixed array).
fn lights(b: &[u8]) -> impl Iterator<Item = &[u8]> {
    (0..light_count(b)).map(move |l| &b[LIGHTS_OFF + l * LIGHT_SIZE..LIGHTS_OFF + (l + 1) * LIGHT_SIZE])
}

/// The cheap test (a few loads) before [`check_settings`].
fn cheap_candidate(r: &[u8]) -> bool {
    (1..=LIGHTS as u32).contains(&u32_at(r, LIGHT_COUNT_OFF))
        && r[USE_REAL_LIGHTS_OFF] <= 1
        && name_ok(u64_at(r, NAME_OFF))
        && sane(f32_at(r, TIME_MULTIPLIER), 0.0, 100.0)
}

/// `rotation` or `flashiness` (0x14 bytes).
fn motion_ok(m: &[u8]) -> bool {
    sane(f32_at(m, 0x00), -1.0e3, 1.0e3)
        && sane(f32_at(m, 0x04), -1.0e3, 1.0e3)
        && sane(f32_at(m, 0x08), -1.0e4, 1.0e4)
        && m[0x10] <= MAX_SMALL
        && m[0x11] <= 1
        && m[0x12] <= 1
}

/// Checks one siren light (0x48 bytes).
fn check_light(e: &[u8]) -> Result<(), &'static str> {
    if BOOLS.clone().any(|o| e[o] > 1) || e[CORONA_FACE_CAMERA] > 1 {
        return Err("light bools not 0/1");
    }
    if !motion_ok(&e[ROTATION..ROTATION + MOTION_SIZE]) {
        return Err("rotation");
    }
    if !motion_ok(&e[FLASHINESS..FLASHINESS + MOTION_SIZE]) {
        return Err("flashiness");
    }
    if !sane(f32_at(e, CORONA_INTENSITY), 0.0, 1.0e4)
        || !sane(f32_at(e, CORONA_SIZE), 0.0, 1.0e3)
        || !sane(f32_at(e, CORONA_PULL), -1.0e3, 1.0e3)
    {
        return Err("corona");
    }
    if !sane(f32_at(e, INTENSITY), 0.0, 1.0e4) {
        return Err("light intensity");
    }
    if e[LIGHT_GROUP] > MAX_SMALL {
        return Err("lightGroup");
    }
    Ok(())
}

/// Checks one `sirenSettings` (0x5e8 bytes): every field the parser
/// declares that can be wrong, in the lights in use.
fn check_settings(b: &[u8]) -> Result<(), &'static str> {
    if b.len() != SETTINGS_SIZE {
        return Err("size");
    }
    if !(1..=LIGHTS as u32).contains(&u32_at(b, LIGHT_COUNT_OFF)) {
        return Err("light count not 1..=20");
    }
    if !sane(f32_at(b, TIME_MULTIPLIER), 0.0, 100.0) {
        return Err("timeMultiplier");
    }
    if !sane(f32_at(b, FALLOFF_MAX), 0.0, 1.0e4) || !sane(f32_at(b, FALLOFF_EXPONENT), 0.0, 1.0e4) {
        return Err("falloff");
    }
    if !sane(f32_at(b, INNER_CONE), 0.0, 360.0) || !sane(f32_at(b, OUTER_CONE), 0.0, 360.0) {
        return Err("cone angles");
    }
    if !sane(f32_at(b, LIGHT_OFFSET), -1.0e3, 1.0e3) {
        return Err("lightOffset");
    }
    if u32_at(b, SEQUENCER_BPM) > 10_000 {
        return Err("sequencerBpm");
    }
    if b[MULTIPLES].iter().any(|&m| m > MAX_SMALL) {
        return Err("head/tail multiples");
    }
    if b[USE_REAL_LIGHTS_OFF] > 1 {
        return Err("useRealLights not a bool");
    }
    if !name_ok(u64_at(b, NAME_OFF)) {
        return Err("name pointer implausible");
    }
    let mut coloured = false;
    for e in lights(b) {
        check_light(e)?;
        coloured |= u32_at(e, COLOR) != 0;
    }
    if !coloured {
        return Err("no light has a colour");
    }
    Ok(())
}

/// The records that validate in `buf` (the bytes at address `base`), at
/// 8-aligned addresses whose offset in `buf` is below `limit`: their
/// addresses, and how many places passed the cheap test.
fn find_records(buf: &[u8], base: usize, limit: usize) -> (Vec<usize>, usize) {
    let mut found = Vec::new();
    let mut candidates = 0;
    if buf.len() < SETTINGS_SIZE {
        return (found, 0);
    }
    let end = (buf.len() - SETTINGS_SIZE + 1).min(limit);
    let mut o = base.wrapping_neg() & (ALIGN - 1);
    while o < end {
        let r = &buf[o..o + SETTINGS_SIZE];
        if cheap_candidate(r) {
            candidates += 1;
            if check_settings(r).is_ok() {
                found.push(base + o);
            }
        }
        o += ALIGN;
    }
    (found, candidates)
}

/// Groups addresses into runs of consecutive records `SETTINGS_SIZE` apart,
/// as (first address, count), in address order (duplicates count once;
/// records of different alignments do not break each other's runs).
fn runs(addrs: &[usize]) -> Vec<(usize, usize)> {
    let set: HashSet<usize> = addrs.iter().copied().collect();
    let mut starts: Vec<usize> = set
        .iter()
        .copied()
        .filter(|&a| a.checked_sub(SETTINGS_SIZE).is_none_or(|p| !set.contains(&p)))
        .collect();
    starts.sort_unstable();
    starts
        .into_iter()
        .map(|s| {
            let mut n = 1;
            while s.checked_add(n * SETTINGS_SIZE).is_some_and(|a| set.contains(&a)) {
                n += 1;
            }
            (s, n)
        })
        .collect()
}

/// The runs of at least `MIN_RUN` valid records in `buf` (the bytes at
/// address `base`), overlapping runs resolved by [`keep_best`], in address
/// order: the whole search on one buffer.
#[cfg(test)]
fn scan_buffer(buf: &[u8], base: usize) -> Vec<(usize, usize)> {
    let (found, _) = find_records(buf, base, usize::MAX);
    let long: Vec<(usize, &[u8])> = runs(&found)
        .into_iter()
        .filter(|r| r.1 >= MIN_RUN)
        .map(|(s, n)| (s, &buf[s - base..s - base + n * SETTINGS_SIZE]))
        .collect();
    keep_best(&long).into_iter().map(|i| (long[i].0, long[i].1.len() / SETTINGS_SIZE)).collect()
}

/// Of runs (start, records back to back) that share bytes, only the one
/// whose records validate the most lights is kept: a real array read on a
/// shifted grid can pass with a light count of 1 taken from inside a light
/// (a `multiples` of 1), but its records validate one light where the real
/// ones validate twenty. The indices kept, in the order given.
fn keep_best(runs: &[(usize, &[u8])]) -> Vec<usize> {
    let score = |r: &[u8]| r.chunks_exact(SETTINGS_SIZE).map(light_count).sum::<usize>();
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by(|&a, &b| score(runs[b].1).cmp(&score(runs[a].1)).then(runs[a].0.cmp(&runs[b].0)));
    let mut kept: Vec<usize> = Vec::new();
    for i in order {
        let (s, r) = runs[i];
        let e = s.saturating_add(r.len());
        let apart = kept.iter().all(|&k| {
            let (ks, kr) = runs[k];
            e <= ks || ks.saturating_add(kr.len()) <= s
        });
        if apart {
            kept.push(i);
        }
    }
    kept.sort_unstable();
    kept
}

/// Joins runs (which must not overlap) of one array: on the same grid, in
/// address order, at most `MAX_GAP` records apart (records that failed a
/// check split an array into runs). Indices into `runs`, each array's in
/// address order.
fn join_arrays(runs: &[(usize, &[u8])]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by_key(|&i| runs[i].0);
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut end = 0usize;
    for i in order {
        let (s, r) = runs[i];
        let joins = s >= end && (s - end).is_multiple_of(SETTINGS_SIZE) && (s - end) / SETTINGS_SIZE <= MAX_GAP;
        if joins && let Some(a) = out.last_mut() {
            a.push(i);
        } else {
            out.push(vec![i]);
        }
        end = s.saturating_add(r.len());
    }
    out
}

/// Whether a run (records back to back) has a light that casts light.
fn has_lit(run: &[u8]) -> bool {
    run.chunks_exact(SETTINGS_SIZE)
        .any(|r| lights(r).any(|e| e[LIGHT_FLAG] == 1 && f32_at(e, INTENSITY) > 0.0))
}

/// The same records (name pointers aside, which differ between copies).
fn same_content(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && a.chunks_exact(SETTINGS_SIZE)
            .zip(b.chunks_exact(SETTINGS_SIZE))
            .all(|(x, y)| x[..NAME_OFF] == y[..NAME_OFF])
}

/// One array: its runs (start, records back to back) in address order.
type Array<'a> = Vec<(usize, &'a [u8])>;

/// The same runs at the same places relative to the array's start, with
/// the same records.
fn same_array(a: &[(usize, &[u8])], b: &[(usize, &[u8])]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| x.0 - a[0].0 == y.0 - b[0].0 && same_content(x.1, y.1))
}

fn array_records(a: &[(usize, &[u8])]) -> usize {
    a.iter().map(|r| r.1.len() / SETTINGS_SIZE).sum()
}

#[derive(Debug, PartialEq, Eq)]
enum Decision {
    /// No array of `MIN_RUN` records or more with a lit light.
    Nothing,
    /// One content, in one place or several (copies): these arrays.
    Scale(Vec<usize>),
    /// Different contents: the arrays of each, by content.
    Ambiguous(Vec<Vec<usize>>),
}

/// What to scale among the arrays found.
fn decide(arrays: &[Array]) -> Decision {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, a) in arrays.iter().enumerate() {
        if array_records(a) < MIN_RUN || !a.iter().any(|r| has_lit(r.1)) {
            continue;
        }
        match groups.iter_mut().find(|g| same_array(&arrays[g[0]], a)) {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    match groups.len() {
        0 => Decision::Nothing,
        1 => Decision::Scale(groups.pop().unwrap()),
        _ => Decision::Ambiguous(groups),
    }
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

/// Lit lights (in use, `light` set) of these records and their intensities.
fn stats<'a>(records: impl IntoIterator<Item = &'a [u8]>) -> Stats {
    let mut s = Stats { min_i: f32::MAX, min_c: f32::MAX, ..Default::default() };
    let mut sum = 0.0f64;
    for b in records {
        for e in lights(b) {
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

/// One run for the log.
fn describe(start: usize, run: &[u8]) -> String {
    let records: Vec<&[u8]> = run.chunks_exact(SETTINGS_SIZE).collect();
    let s = stats(records.iter().copied());
    let lit_records = records.iter().filter(|r| lights(r).any(|e| e[LIGHT_FLAG] == 1)).count();
    let mut ids: Vec<u8> = records.iter().map(|r| r[0]).collect();
    ids.sort_unstable();
    ids.dedup();
    let shown: Vec<u8> = ids.iter().copied().take(24).collect();
    format!(
        "{start:#x} x{} (lit records {lit_records}, lit lights {}, intensity {:.3}..{:.3} mean {:.3}, corona {:.3}..{:.3}, {} distinct ids {shown:?})",
        records.len(),
        s.lit,
        s.min_i,
        s.max_i,
        s.mean_i,
        s.min_c,
        s.max_c,
        ids.len()
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Field {
    Intensity,
    Corona,
}

impl Field {
    fn offset(self) -> usize {
        match self {
            Field::Intensity => INTENSITY,
            Field::Corona => CORONA_INTENSITY,
        }
    }
}

/// (array address, record index, light index, field).
type Key = (usize, u32, u8, Field);

/// What was there (the original) and what was written, per key (f32 bits).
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

/// The writes for record `index` (bytes `rec`) of the array at `array`:
/// (light, field, value), lit lights in use only.
fn plan_record(table: &mut SideTable, array: usize, index: usize, rec: &[u8], factor: f32) -> Vec<(usize, Field, f32)> {
    let corona_factor = factor.sqrt();
    let mut out = Vec::new();
    for (l, e) in lights(rec).enumerate() {
        if e[LIGHT_FLAG] != 1 {
            continue;
        }
        let key = |f| (array, index as u32, l as u8, f);
        if let Some(v) = table.scale(key(Field::Intensity), f32_at(e, INTENSITY), factor) {
            out.push((l, Field::Intensity, v));
        }
        if let Some(v) = table.scale(key(Field::Corona), f32_at(e, CORONA_INTENSITY), corona_factor) {
            out.push((l, Field::Corona, v));
        }
    }
    out
}

#[derive(Debug, Default)]
struct Cost {
    regions: usize,
    region_bytes: u64,
    read_bytes: u64,
    not_resident: u64,
    failed_reads: usize,
    slow_regions: usize,
    candidates: usize,
    records: usize,
    dropped: usize,
    truncated: bool,
}

/// One walk's state.
struct Walk {
    cost: Cost,
    addrs: Vec<usize>,
    deadline: Instant,
    chunks: usize,
    /// The region being read: bytes and time spent in the kernel's copies.
    region_read: u64,
    region_ns: u128,
}

enum Flow {
    Go,
    LeaveRegion,
    Stop,
}

impl Walk {
    fn out_of_budget(&mut self) -> bool {
        if self.cost.read_bytes >= MAX_SCAN_BYTES || Instant::now() >= self.deadline {
            self.cost.truncated = true;
        }
        self.cost.truncated
    }

    fn slow_region(&self) -> bool {
        self.region_read >= SLOW_AFTER
            && u128::from(self.region_read) * 1_000_000_000 < u128::from(SLOW_BYTES_PER_SEC) * self.region_ns.max(1)
    }

    /// Searches `[from, to)` (pages in the working set) a chunk at a time.
    fn span(&mut self, from: usize, to: usize, buf: &mut [u8]) -> Flow {
        let mut at = from;
        while at.saturating_add(SETTINGS_SIZE) <= to {
            let want = (to - at).min(CHUNK + SETTINGS_SIZE).min(buf.len());
            let t = Instant::now();
            let ok = read_into(at, &mut buf[..want]);
            self.region_ns += t.elapsed().as_nanos();
            let new = want.min(CHUNK) as u64;
            self.region_read += new;
            if ok {
                self.cost.read_bytes += new;
                let (found, candidates) = find_records(&buf[..want], at, CHUNK);
                self.cost.candidates += candidates;
                self.cost.records += found.len();
                for a in found {
                    if self.addrs.len() < MAX_ADDRS {
                        self.addrs.push(a);
                    } else {
                        self.cost.dropped += 1;
                    }
                }
            } else {
                self.cost.failed_reads += 1;
            }
            if self.out_of_budget() {
                return Flow::Stop;
            }
            if self.slow_region() {
                self.cost.slow_regions += 1;
                return Flow::LeaveRegion;
            }
            self.chunks += 1;
            if self.chunks.is_multiple_of(SLEEP_EVERY) {
                std::thread::sleep(Duration::from_millis(1));
            } else {
                std::thread::yield_now();
            }
            at += CHUNK;
        }
        Flow::Go
    }

    /// Searches the pages of `[from, to)` that are in the working set.
    fn region(&mut self, from: usize, to: usize, buf: &mut [u8]) -> Flow {
        use windows_sys::Win32::System::ProcessStatus::{K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        self.region_read = 0;
        self.region_ns = 0;
        // SAFETY: plain data.
        let mut info: [PSAPI_WORKING_SET_EX_INFORMATION; 256] = unsafe { std::mem::zeroed() };
        let mut span: Option<usize> = None;
        let mut page = from;
        while page < to {
            let n = ((to - page) / PAGE).min(info.len());
            if n == 0 {
                break;
            }
            for (i, entry) in info[..n].iter_mut().enumerate() {
                entry.VirtualAddress = (page + i * PAGE) as *mut _;
            }
            // SAFETY: `n` entries of the size given; our own process.
            let asked = unsafe {
                K32QueryWorkingSetEx(
                    GetCurrentProcess(),
                    info.as_mut_ptr().cast(),
                    (n * size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32,
                )
            } != 0;
            for (i, entry) in info[..n].iter().enumerate() {
                let at = page + i * PAGE;
                // Bit 0 of the answer: the page is in the working set.
                // SAFETY: plain data the query filled in.
                let valid = asked && unsafe { entry.VirtualAttributes.Flags } & 1 != 0;
                if valid {
                    if span.is_none() {
                        span = Some(at);
                    }
                    continue;
                }
                self.cost.not_resident += PAGE as u64;
                if let Some(s) = span.take() {
                    match self.span(s, at, buf) {
                        Flow::Go => {}
                        other => return other,
                    }
                }
            }
            page += n * PAGE;
        }
        match span {
            Some(s) => self.span(s, page, buf),
            None => Flow::Go,
        }
    }
}

/// Walks the address space: every eligible region outside the title's
/// image and outside `skip` (our scratch reservation's base).
fn walk_memory(buf: &mut [u8], skip: usize, image: (usize, usize), walk: &mut Walk) {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut at = LOWEST;
    while at < HIGHEST {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `info` is plain data that VirtualQuery fills.
        let got = unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
        if got == 0 {
            break;
        }
        let from = info.BaseAddress as usize;
        let to = from.saturating_add(info.RegionSize);
        if to <= at {
            break;
        }
        let in_image = from >= image.0 && from < image.1;
        if eligible(info.State, info.Type, info.Protect) && info.AllocationBase as usize != skip && !in_image {
            walk.cost.regions += 1;
            walk.cost.region_bytes += (to - from) as u64;
            if let Flow::Stop = walk.region(from, to, buf) {
                return;
            }
        }
        at = to;
    }
}

/// Extends the run at `start` (`n` records) one record at a time both ways
/// while the next record validates.
fn extend(start: usize, n: usize, rec: &mut [u8]) -> (usize, usize) {
    let (mut s, mut n) = (start, n);
    for _ in 0..MAX_EXTEND {
        let Some(prev) = s.checked_sub(SETTINGS_SIZE) else { break };
        if !(ptr_ok(prev) && read_into(prev, rec) && check_settings(rec).is_ok()) {
            break;
        }
        s = prev;
        n += 1;
    }
    for _ in 0..MAX_EXTEND {
        let Some(next) = s.checked_add(n * SETTINGS_SIZE) else { break };
        if !(read_into(next, rec) && check_settings(rec).is_ok()) {
            break;
        }
        n += 1;
    }
    (s, n)
}

#[derive(Debug, Default)]
struct Applied {
    arrays: usize,
    records: usize,
    lights: usize,
    coronas: usize,
    changed: usize,
    failed: usize,
    not_writable: usize,
}

/// Scales the lit lights of these runs (start, snapshot), each record only
/// if it still reads as its snapshot.
fn apply(runs: &[(usize, &[u8])], factor: f32) -> Applied {
    let mut table = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let mut done = Applied::default();
    let mut now = [0u8; SETTINGS_SIZE];
    for &(start, run) in runs {
        if !mapped(start, run.len(), true) {
            done.not_writable += 1;
            continue;
        }
        done.arrays += 1;
        for (i, rec) in run.chunks_exact(SETTINGS_SIZE).enumerate() {
            let at = start + i * SETTINGS_SIZE;
            if !read_into(at, &mut now) || now[..] != *rec {
                done.changed += 1;
                continue;
            }
            let writes = plan_record(&mut table, start, i, rec, factor);
            if writes.is_empty() {
                continue;
            }
            done.records += 1;
            for (l, field, v) in writes {
                if !write_f32(at + LIGHTS_OFF + l * LIGHT_SIZE + field.offset(), v) {
                    done.failed += 1;
                    continue;
                }
                match field {
                    Field::Intensity => done.lights += 1,
                    Field::Corona => done.coronas += 1,
                }
            }
        }
    }
    done
}

/// One scan (on its own thread): `true` when the array was found (scaled,
/// or nothing to write at factor 1.0), so no further scan runs.
fn scan_attempt(base: usize, number: usize, factor: f32) -> bool {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    // SAFETY: this thread's own pseudo handle.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
    let started = Instant::now();
    let Some(mut scratch) = Scratch::new(CHUNK + SETTINGS_SIZE + SNAPSHOT_CAP) else {
        tracing::warn!(scan = number, "siren lights: no scratch memory for the scan, nothing is scanned");
        return false;
    };
    let skip = scratch.at as usize;
    let image = (base, base + IMAGE_LEN.load(Ordering::Relaxed));
    let (buf, snap) = scratch.bytes().split_at_mut(CHUNK + SETTINGS_SIZE);
    let mut walk = Walk {
        cost: Cost::default(),
        addrs: Vec::new(),
        deadline: started + MAX_SCAN,
        chunks: 0,
        region_read: 0,
        region_ns: 0,
    };
    walk_memory(buf, skip, image, &mut walk);
    let walk_ms = started.elapsed().as_millis() as u64;

    let all = runs(&walk.addrs);
    let singles = all.iter().filter(|r| r.1 < MIN_RUN).count();
    let mut rec = [0u8; SETTINGS_SIZE];
    let mut long: Vec<(usize, usize)> =
        all.into_iter().filter(|r| r.1 >= MIN_RUN).map(|(s, n)| extend(s, n, &mut rec)).collect();
    long.sort_unstable();
    long.dedup();
    long.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    // Snapshots, read again whole and checked again.
    let mut taken: Vec<(usize, usize, usize)> = Vec::new();
    let (mut off, mut changed, mut over_cap) = (0usize, 0usize, 0usize);
    for &(s, n) in &long {
        let len = n * SETTINGS_SIZE;
        if off + len > snap.len() {
            over_cap += 1;
            continue;
        }
        let dst = &mut snap[off..off + len];
        if !read_into(s, dst) || dst.chunks_exact(SETTINGS_SIZE).any(|r| check_settings(r).is_err()) {
            changed += 1;
            continue;
        }
        taken.push((s, off, len));
        off += len;
    }
    let snap = &*snap;
    let pairs: Vec<(usize, &[u8])> = taken.iter().map(|&(s, o, l)| (s, &snap[o..o + l])).collect();
    let kept: Vec<(usize, &[u8])> = keep_best(&pairs).into_iter().map(|i| pairs[i]).collect();
    let overlapping = pairs.len() - kept.len();
    let arrays: Vec<Array> = join_arrays(&kept).iter().map(|idx| idx.iter().map(|&k| kept[k]).collect()).collect();
    let c = &walk.cost;
    const MIB: u64 = 1 << 20;
    tracing::info!(
        scan = number,
        regions = c.regions,
        region_mb = c.region_bytes / MIB,
        read_mb = c.read_bytes / MIB,
        not_resident_mb = c.not_resident / MIB,
        failed_reads = c.failed_reads,
        slow_regions = c.slow_regions,
        candidates = c.candidates,
        records = c.records,
        dropped = c.dropped,
        single_records = singles,
        runs = pairs.len(),
        overlapping,
        arrays = arrays.len(),
        changed,
        over_cap,
        truncated = c.truncated,
        walk_ms,
        ms = started.elapsed().as_millis() as u64,
        "siren lights: scan {number} cost"
    );
    let mut by_size: Vec<usize> = (0..arrays.len()).collect();
    by_size.sort_by_key(|&i| std::cmp::Reverse(array_records(&arrays[i])));
    for &i in by_size.iter().take(RUNS_LOGGED) {
        let a = &arrays[i];
        let parts: Vec<String> = a.iter().map(|&(s, r)| describe(s, r)).collect();
        tracing::info!(
            scan = number,
            "siren lights: array {i}: {} records in {} runs: {}",
            array_records(a),
            a.len(),
            parts.join("; ")
        );
    }
    let name = |i: usize| format!("{:#x}x{}", arrays[i][0].0, array_records(&arrays[i]));

    let chosen: Vec<usize> = match decide(&arrays) {
        Decision::Nothing => {
            tracing::info!(
                scan = number,
                runs = pairs.len(),
                single_records = singles,
                records = c.records,
                read_mb = c.read_bytes / MIB,
                truncated = c.truncated,
                "siren lights: scan found no siren settings array (no run of 2+ valid records with a lit light), nothing is scaled"
            );
            return false;
        }
        Decision::Scale(idx) => idx,
        Decision::Ambiguous(groups) => {
            let listed: Vec<String> =
                groups.iter().map(|g| g.iter().map(|&i| name(i)).collect::<Vec<_>>().join("=")).collect();
            if !ALL_ARRAYS.load(Ordering::Relaxed) {
                tracing::warn!(
                    scan = number,
                    arrays = %listed.join(", "),
                    "siren lights: {} different siren settings arrays validated, nothing is scaled (LARP_SIREN_LIGHTS_ALL_ARRAYS=1 scales them all)",
                    groups.len()
                );
                return false;
            }
            tracing::info!(scan = number, arrays = %listed.join(", "), "siren lights: different arrays validated, all scaled (LARP_SIREN_LIGHTS_ALL_ARRAYS)");
            groups.into_iter().flatten().collect()
        }
    };
    let listed: Vec<String> = chosen.iter().map(|&i| name(i)).collect();
    if factor <= 1.0 {
        tracing::info!(
            scan = number,
            arrays = %listed.join(", "),
            "siren lights: found the siren settings array, LARP_SIREN_LIGHTS is 1.0 so nothing is scaled"
        );
        return true;
    }
    let targets: Vec<(usize, &[u8])> = chosen.iter().flat_map(|&i| arrays[i].iter().copied()).collect();
    let done = apply(&targets, factor);
    tracing::info!(
        scan = number,
        arrays = %listed.join(", "),
        runs = done.arrays,
        records = done.records,
        entries = done.lights,
        coronas = done.coronas,
        factor,
        corona_factor = factor.sqrt(),
        changed = done.changed,
        failed = done.failed,
        not_writable = done.not_writable,
        "siren lights: scaled {} records ({} lit entries) by {factor}",
        done.records,
        done.lights
    );
    tracing::info!(
        "siren lights: vehicles hold only a siren settings id, so they should read these records live; if the title copies them per vehicle at spawn, only vehicles created from now on change"
    );
    // Found: something scaled, or nothing left to scale; records that
    // changed under the scan are looked at again by the next one.
    done.records > 0 || (done.arrays > 0 && done.changed == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid record: light count `count`, `lit` = (light, intensity, corona intensity).
    fn record(id: u8, count: u32, lit: &[(usize, f32, f32)]) -> Vec<u8> {
        let mut b = vec![0u8; SETTINGS_SIZE];
        b[0] = id;
        b[TIME_MULTIPLIER..TIME_MULTIPLIER + 4].copy_from_slice(&1.0f32.to_le_bytes());
        b[FALLOFF_MAX..FALLOFF_MAX + 4].copy_from_slice(&50.0f32.to_le_bytes());
        b[FALLOFF_EXPONENT..FALLOFF_EXPONENT + 4].copy_from_slice(&8.0f32.to_le_bytes());
        b[INNER_CONE..INNER_CONE + 4].copy_from_slice(&30.0f32.to_le_bytes());
        b[OUTER_CONE..OUTER_CONE + 4].copy_from_slice(&60.0f32.to_le_bytes());
        b[SEQUENCER_BPM..SEQUENCER_BPM + 4].copy_from_slice(&220u32.to_le_bytes());
        b[0x24..0x28].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        for m in MULTIPLES {
            b[m] = 1;
        }
        b[LIGHT_COUNT_OFF..LIGHT_COUNT_OFF + 4].copy_from_slice(&count.to_le_bytes());
        for l in 0..LIGHTS {
            let e = LIGHTS_OFF + l * LIGHT_SIZE;
            b[e + INTENSITY..e + INTENSITY + 4].copy_from_slice(&0.5f32.to_le_bytes());
            b[e + COLOR..e + COLOR + 4].copy_from_slice(&0xffff_0000u32.to_le_bytes());
            b[e + FLASHINESS..e + FLASHINESS + 4].copy_from_slice(&std::f32::consts::PI.to_le_bytes());
            b[e + ROTATION + 0x0c..e + ROTATION + 0x10].copy_from_slice(&0xaaaa_5555u32.to_le_bytes());
            b[e + ROTATION + 0x10] = 1;
            b[e + CORONA_PULL..e + CORONA_PULL + 4].copy_from_slice(&0.15f32.to_le_bytes());
            b[e + LIGHT_GROUP + 1] = 200;
        }
        for &(l, i, c) in lit {
            let e = LIGHTS_OFF + l * LIGHT_SIZE;
            b[e + LIGHT_FLAG] = 1;
            b[e + INTENSITY..e + INTENSITY + 4].copy_from_slice(&i.to_le_bytes());
            b[e + CORONA_INTENSITY..e + CORONA_INTENSITY + 4].copy_from_slice(&c.to_le_bytes());
        }
        b
    }

    fn put_f32(b: &mut [u8], off: usize, v: f32) {
        b[off..off + 4].copy_from_slice(&v.to_le_bytes());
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
    fn sirens_sane_rejects_garbage_floats() {
        assert!(sane(0.0, 0.0, 1.0));
        assert!(sane(-0.0, 0.0, 1.0));
        assert!(sane(0.5, 0.0, 1.0));
        assert!(!sane(1.5, 0.0, 1.0));
        assert!(!sane(f32::NAN, 0.0, 1.0));
        assert!(!sane(f32::INFINITY, 0.0, f32::INFINITY));
        // A small integer read as a float is denormal.
        assert!(!sane(f32::from_bits(20), 0.0, 1.0));
        assert!(!sane(f32::from_bits(0x0000_7fff), 0.0, 1.0));
    }

    #[test]
    fn sirens_settings_checks() {
        let good = record(7, 20, &[(0, 2.0, 1.5)]);
        assert_eq!(check_settings(&good), Ok(()));
        assert_eq!(check_settings(&good[1..]), Err("size"));
        let mut bad = good.clone();
        bad[LIGHTS_OFF + 3 * LIGHT_SIZE + 0x46] = 2;
        assert_eq!(check_settings(&bad), Err("light bools not 0/1"));
        let mut bad = good.clone();
        bad[LIGHTS_OFF + 3 * LIGHT_SIZE + CORONA_FACE_CAMERA] = 9;
        assert_eq!(check_settings(&bad), Err("light bools not 0/1"));
        let mut bad = good.clone();
        put_f32(&mut bad, INNER_CONE, f32::NAN);
        assert_eq!(check_settings(&bad), Err("cone angles"));
        let mut bad = good.clone();
        bad[NAME_OFF + 7] = 0xff;
        assert_eq!(check_settings(&bad), Err("name pointer implausible"));
        let mut bad = good.clone();
        bad[LIGHT_COUNT_OFF..LIGHT_COUNT_OFF + 4].copy_from_slice(&21u32.to_le_bytes());
        assert_eq!(check_settings(&bad), Err("light count not 1..=20"));
        let mut bad = good.clone();
        bad[LIGHT_COUNT_OFF..LIGHT_COUNT_OFF + 4].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(check_settings(&bad), Err("light count not 1..=20"));
        let mut bad = good.clone();
        bad[LIGHTS_OFF + ROTATION + 0x11] = 3;
        assert_eq!(check_settings(&bad), Err("rotation"));
        let mut bad = good.clone();
        put_f32(&mut bad, LIGHTS_OFF + LIGHT_SIZE + FLASHINESS + 8, f32::from_bits(7));
        assert_eq!(check_settings(&bad), Err("flashiness"));
        let mut bad = good.clone();
        bad[SEQUENCER_BPM..SEQUENCER_BPM + 4].copy_from_slice(&0x4000_0000u32.to_le_bytes());
        assert_eq!(check_settings(&bad), Err("sequencerBpm"));
        let mut bad = good.clone();
        bad[USE_REAL_LIGHTS_OFF] = 7;
        assert_eq!(check_settings(&bad), Err("useRealLights not a bool"));
        let mut bad = good.clone();
        bad[LIGHTS_OFF + LIGHT_GROUP] = 200;
        assert_eq!(check_settings(&bad), Err("lightGroup"));
        let mut bad = good.clone();
        put_f32(&mut bad, LIGHTS_OFF + 2 * LIGHT_SIZE + INTENSITY, -1.0);
        assert_eq!(check_settings(&bad), Err("light intensity"));
        // No colour anywhere: zeros with a count are not a record.
        let mut bad = good.clone();
        for l in 0..LIGHTS {
            let e = LIGHTS_OFF + l * LIGHT_SIZE + COLOR;
            bad[e..e + 4].fill(0);
        }
        assert_eq!(check_settings(&bad), Err("no light has a colour"));
        // Lights past the count are neither checked nor scaled.
        let mut short = record(8, 2, &[(1, 2.0, 1.0)]);
        short[LIGHTS_OFF + 5 * LIGHT_SIZE + 0x42] = 0x7f;
        assert_eq!(check_settings(&short), Ok(()));
        assert_eq!(lights(&short).count(), 2);
        let mut zeros = vec![0u8; SETTINGS_SIZE];
        zeros[LIGHT_COUNT_OFF] = 20;
        assert!(check_settings(&zeros).is_err());
    }

    #[test]
    fn sirens_stats_count_lit_lights_in_use() {
        let a = record(7, 20, &[(0, 2.0, 1.5)]);
        let b = record(9, 20, &[(1, 4.0, 0.5), (2, 1.0, 3.0)]);
        let s = stats([a.as_slice(), b.as_slice()]);
        assert_eq!(s.lit, 3);
        assert_eq!((s.min_i, s.max_i, s.min_c, s.max_c), (1.0, 4.0, 0.5, 3.0));
        assert!((s.mean_i - 7.0 / 3.0).abs() < 1e-6);
        // Light 3 lit but past a count of 2.
        let c = record(1, 2, &[(3, 9.0, 9.0)]);
        assert_eq!(stats([c.as_slice()]), Stats::default());
    }

    #[test]
    fn sirens_eligible_regions() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_GUARD,
            PAGE_NOCACHE, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOMBINE,
        };
        assert!(eligible(MEM_COMMIT, MEM_PRIVATE, PAGE_READWRITE));
        assert!(eligible(MEM_COMMIT, MEM_MAPPED, PAGE_READWRITE));
        assert!(!eligible(MEM_COMMIT, MEM_IMAGE, PAGE_READWRITE));
        assert!(!eligible(MEM_RESERVE, MEM_PRIVATE, PAGE_READWRITE));
        assert!(!eligible(MEM_COMMIT, MEM_PRIVATE, PAGE_READONLY));
        assert!(!eligible(MEM_COMMIT, MEM_PRIVATE, PAGE_EXECUTE_READWRITE));
        assert!(!eligible(MEM_COMMIT, MEM_PRIVATE, PAGE_READWRITE | PAGE_GUARD));
        assert!(!eligible(MEM_COMMIT, MEM_PRIVATE, PAGE_READWRITE | PAGE_NOCACHE));
        assert!(!eligible(MEM_COMMIT, MEM_PRIVATE, PAGE_READWRITE | PAGE_WRITECOMBINE));
    }

    /// `records` back to back from offset `at` of a buffer of `len` bytes of noise.
    fn buffer(len: usize, at: usize, records: &[Vec<u8>]) -> Vec<u8> {
        // Deterministic noise: small integers, pointers and floats mixed.
        let mut b = vec![0u8; len];
        let mut x = 0x1234_5678_9abc_def0u64;
        for chunk in b.chunks_exact_mut(8) {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let v = match x % 4 {
                0 => x % 21,
                1 => 0x0000_01f0_0000_0000 | (x & 0xffff_fff8),
                2 => u64::from((x as f32 / u64::MAX as f32).to_bits()),
                _ => x,
            };
            chunk.copy_from_slice(&v.to_le_bytes());
        }
        for (i, r) in records.iter().enumerate() {
            b[at + i * SETTINGS_SIZE..at + (i + 1) * SETTINGS_SIZE].copy_from_slice(r);
        }
        b
    }

    #[test]
    fn sirens_scan_buffer_finds_the_array() {
        let recs: Vec<Vec<u8>> = (0..5u8).map(|i| record(i, 20, &[(usize::from(i), 1.0 + f32::from(i), 2.0)])).collect();
        let base = 0x7_0000_0000usize;
        let at = 0x3008;
        let buf = buffer(0x8000 + 5 * SETTINGS_SIZE, at, &recs);
        assert_eq!(scan_buffer(&buf, base), vec![(base + at, 5)]);
        // A single record is no run.
        let buf1 = buffer(0x4000, 0x1000, &recs[..1]);
        assert!(scan_buffer(&buf1, base).is_empty());
        let (found, candidates) = find_records(&buf1, base, usize::MAX);
        assert!(found.contains(&(base + 0x1000)), "{found:x?}");
        assert!(candidates >= 1);
        // Records off the 8-byte grid are not looked at.
        let buf4 = buffer(0x8000 + 5 * SETTINGS_SIZE, at + 4, &recs);
        assert!(scan_buffer(&buf4, base).is_empty());
        // A base that is not aligned: the grid follows addresses, not offsets.
        assert_eq!(scan_buffer(&buf4, base + 4), vec![(base + 4 + at + 4, 5)]);
        // A broken record splits the run.
        let mut broken = recs.clone();
        broken[2][USE_REAL_LIGHTS_OFF] = 5;
        let bufb = buffer(0x8000 + 5 * SETTINGS_SIZE, at, &broken);
        assert_eq!(scan_buffer(&bufb, base), vec![(base + at, 2), (base + at + 3 * SETTINGS_SIZE, 2)]);
    }

    #[test]
    fn sirens_find_records_respects_the_limit() {
        // A record at offset 0x10: found with a limit above it, not at or below.
        let r = record(1, 20, &[(0, 2.0, 1.0)]);
        let buf = buffer(0x10 + SETTINGS_SIZE, 0x10, std::slice::from_ref(&r));
        let base = 0x10_0000;
        assert_eq!(find_records(&buf, base, 0x18).0, vec![base + 0x10]);
        assert!(find_records(&buf, base, 0x10).0.is_empty());
        // A record cut by the buffer's end is not read.
        assert!(find_records(&buf[..buf.len() - 1], base, usize::MAX).0.is_empty());
        assert!(find_records(&[], base, usize::MAX).0.is_empty());
    }

    #[test]
    fn sirens_runs_group_consecutive_elements() {
        let s = SETTINGS_SIZE;
        let a = 0x10_0000usize;
        let b = 0x20_0000usize;
        let c = 0x30_0000usize;
        let got = runs(&[a + 2 * s, a, a + s, b, b, c + s, c + 3 * s]);
        assert_eq!(got, vec![(a, 3), (b, 1), (c + s, 1), (c + 3 * s, 1)]);
        assert!(runs(&[]).is_empty());
        // No overflow at the top of the address space.
        assert_eq!(runs(&[usize::MAX - 4, usize::MAX]), vec![(usize::MAX - 4, 1), (usize::MAX, 1)]);
        // A record 8 bytes over does not break the run beside it.
        assert_eq!(runs(&[a, a + 8, a + s]), vec![(a, 2), (a + 8, 1)]);
    }

    #[test]
    fn sirens_decide_one_array_copies_or_several() {
        let one: Vec<u8> = [record(1, 20, &[(0, 2.0, 1.0)]), record(2, 20, &[(1, 3.0, 1.0)])].concat();
        let mut copy = one.clone();
        // Copies may differ in their name pointers only.
        copy[NAME_OFF] = 0x40;
        copy[NAME_OFF + 2] = 0x10;
        let other: Vec<u8> = [record(5, 20, &[(0, 1.0, 1.0)]), record(6, 20, &[(0, 1.0, 1.0)])].concat();
        let unlit: Vec<u8> = [record(8, 20, &[]), record(9, 20, &[])].concat();
        let single = record(3, 20, &[(0, 2.0, 1.0)]);
        // One array of one run.
        let arr = |at: usize, run: &[u8]| vec![(at, run.to_vec())];
        // Arrays as the scan builds them: (start, records) runs.
        fn decide_owned(arrays: &[Vec<(usize, Vec<u8>)>]) -> Decision {
            let borrowed: Vec<Array> = arrays.iter().map(|a| a.iter().map(|(s, r)| (*s, r.as_slice())).collect()).collect();
            decide(&borrowed)
        }
        assert_eq!(decide_owned(&[]), Decision::Nothing);
        assert_eq!(decide_owned(&[arr(0x1000, &unlit), arr(0x9000, &single)]), Decision::Nothing);
        assert_eq!(decide_owned(&[arr(0x1000, &unlit), arr(0x9000, &one)]), Decision::Scale(vec![1]));
        assert_eq!(
            decide_owned(&[arr(0x1000, &one), arr(0x9000, &copy), arr(0x20000, &single)]),
            Decision::Scale(vec![0, 1])
        );
        assert_eq!(
            decide_owned(&[arr(0x1000, &one), arr(0x9000, &other), arr(0x20000, &copy)]),
            Decision::Ambiguous(vec![vec![0, 2], vec![1]])
        );
        // Same records but a different intensity: different content.
        let mut changed = one.clone();
        put_f32(&mut changed, LIGHTS_OFF + INTENSITY, 2.5);
        assert!(matches!(decide_owned(&[arr(0x1000, &one), arr(0x9000, &changed)]), Decision::Ambiguous(_)));
        // An array split by a record that failed: one array of two runs; its
        // copy matches only with the same gap.
        let split = vec![(0x1000, one.clone()), (0x1000 + 3 * SETTINGS_SIZE, other.clone())];
        let split_copy = vec![(0x50000, copy.clone()), (0x50000 + 3 * SETTINGS_SIZE, other.clone())];
        let wider = vec![(0x90000, one.clone()), (0x90000 + 4 * SETTINGS_SIZE, other.clone())];
        assert_eq!(decide_owned(&[split.clone(), split_copy]), Decision::Scale(vec![0, 1]));
        assert!(matches!(decide_owned(&[split, wider]), Decision::Ambiguous(_)));
        let d = describe(0x1000, &one);
        assert!(d.starts_with("0x1000 x2 (lit records 2, lit lights 2"), "{d}");
        assert!(d.contains("2 distinct ids [1, 2]"), "{d}");
    }

    #[test]
    fn sirens_overlapping_runs_keep_the_real_grid() {
        let real: Vec<u8> = (0..3u8).map(|i| record(i, 20, &[(0, 2.0, 1.0)])).collect::<Vec<_>>().concat();
        let shifted: Vec<u8> = (0..3u8).map(|i| record(i, 1, &[(0, 2.0, 1.0)])).collect::<Vec<_>>().concat();
        let far: Vec<u8> = (0..2u8).map(|i| record(i, 1, &[(0, 2.0, 1.0)])).collect::<Vec<_>>().concat();
        let a = 0x10_0000usize;
        // The shifted reading starts before the real array and overlaps it.
        let runs = [(a - 0x38, shifted.as_slice()), (a, real.as_slice()), (a + 0x10_0000, far.as_slice())];
        assert_eq!(keep_best(&runs), vec![1, 2]);
        // Runs that only touch both stay.
        let touching = [(a, real.as_slice()), (a + real.len(), shifted.as_slice())];
        assert_eq!(keep_best(&touching), vec![0, 1]);
        assert!(keep_best(&[]).is_empty());
    }

    #[test]
    fn sirens_runs_join_into_arrays_across_small_gaps() {
        let two: Vec<u8> = [record(1, 20, &[(0, 2.0, 1.0)]), record(2, 20, &[(0, 2.0, 1.0)])].concat();
        let s = SETTINGS_SIZE;
        let a = 0x10_0000usize;
        let b = 0x40_0000usize;
        let runs = [
            (b, two.as_slice()),
            // Two records failed between these: one array.
            (a + 4 * s, two.as_slice()),
            (a, two.as_slice()),
            // Five records apart: another array.
            (a + 11 * s, two.as_slice()),
            // Off the grid: another array.
            (a + 13 * s + 8, two.as_slice()),
        ];
        assert_eq!(join_arrays(&runs), vec![vec![2, 1], vec![3], vec![4], vec![0]]);
        assert!(join_arrays(&[]).is_empty());
    }

    #[test]
    fn sirens_scaling_is_idempotent_and_keyed_by_array_and_record() {
        let mut t = SideTable::default();
        let array = 0x5_0000_0000usize;
        let mut recs = vec![record(3, 20, &[(0, 2.0, 4.0)]), record(3, 20, &[(1, 1.0, 1.0)])];
        let mut writes = Vec::new();
        for (i, r) in recs.iter().enumerate() {
            writes.push(plan_record(&mut t, array, i, r, 2.25));
        }
        // Only lit lights: one light and one corona per record; corona by sqrt(factor).
        assert_eq!(writes.iter().map(Vec::len).sum::<usize>(), 4);
        for (r, w) in recs.iter_mut().zip(&writes) {
            for &(l, f, v) in w {
                put_f32(r, LIGHTS_OFF + l * LIGHT_SIZE + f.offset(), v);
            }
        }
        let e0 = LIGHTS_OFF;
        assert_eq!(f32_at(&recs[0], e0 + INTENSITY), 4.5);
        assert_eq!(f32_at(&recs[0], e0 + CORONA_INTENSITY), 6.0);
        // An unlit light keeps its 0.5.
        assert_eq!(f32_at(&recs[0], LIGHTS_OFF + 2 * LIGHT_SIZE + INTENSITY), 0.5);
        // A rescan of the same array changes nothing, and the originals are kept.
        for (i, r) in recs.iter().enumerate() {
            assert!(plan_record(&mut t, array, i, r, 2.25).is_empty());
        }
        assert_eq!(t.seen[&(array, 0, 0, Field::Intensity)], (2.0f32.to_bits(), 4.5f32.to_bits()));
        // The same records at another address are another array (a copy).
        assert_eq!(plan_record(&mut t, array + 0x10_0000, 0, &record(3, 20, &[(0, 2.0, 4.0)]), 2.25).len(), 2);
        // A reload puts original values back: scaled once more, not compounded.
        let reloaded = record(3, 20, &[(0, 2.0, 4.0)]);
        let w = plan_record(&mut t, array, 0, &reloaded, 2.25);
        assert_eq!(w, vec![(0, Field::Intensity, 4.5), (0, Field::Corona, 6.0)]);
        // Factor 1 writes nothing.
        let mut t1 = SideTable::default();
        assert!(plan_record(&mut t1, array, 0, &record(1, 20, &[(0, 2.0, 1.0)]), 1.0).is_empty());
        // A lit light past the count is not written.
        assert!(plan_record(&mut t1, array, 0, &record(1, 2, &[(4, 2.0, 1.0)]), 2.0).is_empty());
    }

    #[test]
    fn sirens_kernel_reads_fail_instead_of_faulting() {
        let src: Vec<u64> = (0..64).collect();
        let mut dst = [0u8; 16];
        assert!(read_into(src.as_ptr() as usize + 8, &mut dst));
        assert_eq!(u64_at(&dst, 0), 1);
        // The null page is never mapped.
        assert!(!read_into(0x100, &mut dst));
        assert!(read_into(0x100, &mut []));
    }

    #[test]
    fn sirens_extend_grows_a_run_in_memory() {
        let recs: Vec<Vec<u8>> = (0..6u8).map(|i| record(i, 20, &[(0, 2.0, 1.0)])).collect();
        let mut words = vec![0u64; (8 * SETTINGS_SIZE) / 8];
        let bytes = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), 8 * SETTINGS_SIZE) };
        for (i, r) in recs.iter().enumerate() {
            bytes[(i + 1) * SETTINGS_SIZE..(i + 2) * SETTINGS_SIZE].copy_from_slice(r);
        }
        let first = words.as_ptr() as usize + SETTINGS_SIZE;
        let mut rec = [0u8; SETTINGS_SIZE];
        // Found as records 2 and 3: grows to all six (zeros on either side end it).
        assert_eq!(extend(first + 2 * SETTINGS_SIZE, 2, &mut rec), (first, 6));
    }
}
