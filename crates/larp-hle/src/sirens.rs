//! Emergency light bars light their surroundings more strongly
//! (`LARP_SIREN_LIGHTS=<factor>`, 1.0 to 3.0) and further
//! (`LARP_SIREN_RANGE=<factor>`, 1.0 to 4.0, by default the intensity
//! factor), build 1.0.2.1 (`b99f876b`, RVAs from the preferred base
//! `0x140000000`).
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
//! light). The constructor (`0x14375f270`) sets `id` 0xff, `sequencerBpm`
//! 200, the head/tail multiples 1 and the light count 20.
//!
//! Where the loaded records live is not known from the executable: the
//! carcols container class (vtable `0x146503170`) and its only (static)
//! instance are unused and always empty, and no `sirenSettings` is ever
//! constructed. So this module looks for them by their shape:
//!
//! 1. 20 s in the world (again at 1, 3, 10, 20 and 40 minutes until something is done),
//!    one scan on a background thread of low priority. It lists the
//!    committed, read-write private and mapped regions (no image, guard,
//!    uncached or write-combined pages, not the title's image, not its own
//!    scratch memory) and reads them by class, the title's first: the
//!    runtime places every `XMemVirtualAlloc` reservation of the title at or
//!    above 4 GiB and below 2^40 (`xmem`, `address_range`), while the host's
//!    own memory (its heap, the GPU side's copies and caches, which also
//!    serves `XMemAllocDefault`) lies above 2^40. Order: title private
//!    (its heaps), title views (its physical pages), the low 4 GiB, host
//!    private, host views. Only pages in the working set are read
//!    (`QueryWorkingSetEx`, so nothing is paged in), 1 MiB at a time through
//!    the kernel (`ReadProcessMemory` of our own process, which fails
//!    instead of faulting on memory freed meanwhile). Bounded: 8 GiB, 45 s,
//!    a region read slower than 50 MB/s is left. The cost is logged by
//!    class.
//! 2. A cheap test (id 1..=254, light count 1..=20, `sequencerBpm`
//!    10..=3000, head/tail multiples 1..=16, `useRealLights` a bool, a
//!    plausible name pointer, a positive `timeMultiplier`: zeroed and
//!    constant-filled memory fails at the first byte or the count), then
//!    every field: floats finite, in range and not denormal, positive
//!    `timeMultiplier` and falloff, bools 0/1, small counts small, most
//!    lights in use coloured with full alpha, a non-zero sequencer pattern,
//!    not all lights in use identical, unused lights' bools 0/1.
//! 3. Diagnosis: the strongest 64 records are logged (address, class, id,
//!    lights, lit lights, intensity range, strength) and the distances
//!    between consecutive records are counted (the top 8 logged). Records
//!    0x5e8 apart form runs; a dominant other distance (records inside a
//!    bigger element) forms runs at that stride too. Runs are extended both
//!    ways, read again, overlapping readings resolved toward the one that
//!    validates the most lights (a real record read on a shifted grid can
//!    pass with a light count of 1), and joined into arrays across up to 4
//!    failed records.
//! 4. Scaling: when the arrays with a lit light all hold the same records
//!    (one array, or copies), their lit lights are scaled: `intensity` by
//!    the factor, the corona intensity by its square root, and each record
//!    with a lit light has its `lightFalloffMax` (the distance its cast
//!    lights reach) scaled by the range factor, to at most 1000; the falloff
//!    exponent and the cone angles stay. Values are capped within what the
//!    validation accepts, so a rescan finds scaled records. Several different
//!    arrays: none is scaled, all are logged (`LARP_SIREN_LIGHTS_ALL_ARRAYS=1`
//!    scales them all). No array at all but 8 or more strong single records
//!    (a lit light) with distinct ids, at most 1024: records allocated one by
//!    one, each scaled where it is. A side table keyed by (address, record,
//!    light, field) keeps what was there and what was written, so a rescan
//!    never compounds; each record is read again just before its writes and
//!    left alone if a byte differs from what was validated. A scan that finds
//!    strong singles and does nothing says why in one line.
//!
//! Vehicles: a carvariations entry holds only a u8 siren settings id
//! (`+0x6a`), and no per-vehicle copy of a `sirenSettings` was found in the
//! code, so vehicles most likely read the shared records live. Not proven:
//! if the title copied a record per vehicle at spawn, only vehicles created
//! after the scaling would change (the log says so).
//!
//! Without `LARP_SIREN_LIGHTS` (unset or empty) the module is inert: nothing
//! is scanned, nothing is logged, and `poll` returns after one atomic load.
//! Any set value, `1` or `1.0` included, scans and reports; only a factor
//! (intensity or range) above 1.0 also writes. `LARP_SIREN_RANGE=1` keeps
//! the title's reach. Nothing of the title is hooked.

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
const ID: usize = 0x00;
const TIME_MULTIPLIER: usize = 0x04;
const FALLOFF_MAX: usize = 0x08;
const FALLOFF_EXPONENT: usize = 0x0c;
const INNER_CONE: usize = 0x10;
const OUTER_CONE: usize = 0x14;
const LIGHT_OFFSET: usize = 0x18;
const TEXTURE_NAME: usize = 0x1c;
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
const MOTION_SEQUENCER: usize = 0x0c;
const CORONA_INTENSITY: usize = 0x28;
const CORONA_SIZE: usize = 0x2c;
const CORONA_PULL: usize = 0x30;
const CORONA_FACE_CAMERA: usize = 0x34;
const COLOR: usize = 0x38;
const INTENSITY: usize = 0x3c;
const LIGHT_GROUP: usize = 0x40;
const BOOLS: std::ops::RangeInclusive<usize> = 0x42..=0x47;
const LIGHT_FLAG: usize = 0x45;

// What real data keeps to.
const IDS: std::ops::RangeInclusive<u8> = 1..=254;
const COUNTS: std::ops::RangeInclusive<u32> = 1..=20;
const BPM: std::ops::RangeInclusive<u32> = 10..=3000;
const HEAD_MULTIPLES: std::ops::RangeInclusive<u8> = 1..=16;
const MAX_LIGHT_MULTIPLES: u8 = 16;
const MAX_LIGHT_GROUP: u8 = 64;
/// Upper bounds validation accepts (inclusive): scaled values are capped at
/// or below them, so a rescan validates a scaled record as before.
const MAX_FALLOFF: f32 = 1.0e4;
const MAX_INTENSITY: f32 = 1.0e4;
/// `lightFalloffMax` is never scaled past this (and never more than the
/// range factor, at most `MAX_RANGE`, times the original).
const FALLOFF_CAP: f32 = 1000.0;
const MAX_FACTOR: f32 = 3.0;
const MAX_RANGE: f32 = 4.0;

/// Same pause/frontend globals `crate::vehicle` reads for "in play".
const UI_FRONTEND_ACTIVE: usize = 0x0984_8c01;
const USER_PAUSE: usize = 0x0abb_e2e0;
const MENU_PAUSE: usize = 0x0abb_e2e1;
const SYS_PAUSE: usize = 0x0744_6278;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;

/// When scans start, in ms since the player was first in the world.
const SCAN_AT_MS: [u64; 6] = [20_000, 60_000, 180_000, 600_000, 1_200_000, 2_400_000];
const POLL_EVERY_MS: u64 = 1_000;
/// Records are aligned to this (the array's 8-byte alignment).
const ALIGN: usize = 8;
const PAGE: usize = 4096;
/// Bytes copied and searched at once (plus one record of overlap).
const CHUNK: usize = 1 << 20;
/// Snapshots: half for runs, half for single records (in the scratch
/// reservation).
const SNAPSHOT_CAP: usize = 8 << 20;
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
/// Distances counted between consecutive records, at most.
const MAX_STRIDE: usize = 0x1_0000;
/// A distance is a stride when it is the most common one, seen this often
/// and for at least a quarter of all distances.
const MIN_STRIDE_SEEN: usize = 4;
const STRONG_LOGGED: usize = 64;
const DISTANCES_LOGGED: usize = 8;
const ARRAYS_LOGGED: usize = 16;
/// Single records scaled one by one: at least this many distinct ids, at
/// most this many records.
const MIN_DISTINCT_IDS: usize = 8;
const MAX_SINGLES: usize = 1024;
const LOWEST: usize = 0x1_0000;
const HIGHEST: usize = 1 << 47;
const LOW_4G: usize = 1 << 32;
/// Where `xmem` places the title's reservations: `[LOW_4G, TITLE_TOP)`.
const TITLE_TOP: usize = 1 << 40;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The title's image, `[BASE, BASE + IMAGE_LEN)`, is not scanned.
static IMAGE_LEN: AtomicUsize = AtomicUsize::new(0);
/// The intensity factor as f32 bits; 1.0 writes no intensity.
static FACTOR: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// The range (`lightFalloffMax`) factor as f32 bits; 1.0 keeps the reach.
static RANGE: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// `LARP_SIREN_LIGHTS_ALL_ARRAYS`: several different arrays are all scaled.
static ALL_ARRAYS: AtomicBool = AtomicBool::new(false);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static NEXT_POLL_MS: AtomicU64 = AtomicU64::new(0);
static FIRST_IN_WORLD_MS: AtomicU64 = AtomicU64::new(0);
/// Scans started so far.
static ATTEMPT: AtomicUsize = AtomicUsize::new(0);
static SCAN_BUSY: AtomicBool = AtomicBool::new(false);
/// Done (or out of attempts): no more scans.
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
    let v = v.clamp(1.0, MAX_FACTOR);
    (v > 1.0).then_some(v)
}

/// `LARP_SIREN_RANGE`: a number clamped to 1.0..=4.0; unset, empty or not a
/// finite number gives `intensity` (the factor of `LARP_SIREN_LIGHTS`, 1.0
/// when that writes nothing), so `LARP_SIREN_LIGHTS=2` doubles the reach too.
fn parse_range(raw: Option<&str>, intensity: f32) -> f32 {
    match raw.and_then(|r| r.trim().parse::<f32>().ok()).filter(|v| v.is_finite()) {
        Some(v) => v.clamp(1.0, MAX_RANGE),
        None => intensity,
    }
}

/// What a scaling does: lit lights' `intensity` by `intensity` (the corona
/// by its square root), the record's `lightFalloffMax` by `range`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Factors {
    intensity: f32,
    range: f32,
}

impl Factors {
    fn writes(self) -> bool {
        self.intensity > 1.0 || self.range > 1.0
    }
}

/// Whether a variable asks for something at all: set and not empty (any
/// value, `1` or `1.0` included).
fn requested(raw: Option<&str>) -> bool {
    raw.is_some_and(|r| !r.trim().is_empty())
}

fn factors() -> Factors {
    Factors {
        intensity: f32::from_bits(FACTOR.load(Ordering::Relaxed)),
        range: f32::from_bits(RANGE.load(Ordering::Relaxed)),
    }
}

/// Arms the scan (and, with a factor above 1.0, the scaling) on
/// build 1.0.2.1. Call before the title runs. Does nothing at all (no log
/// line) while `LARP_SIREN_LIGHTS` is unset or empty.
pub fn install_for(blake3_hex: &str, base: usize) {
    let raw = std::env::var("LARP_SIREN_LIGHTS").ok();
    if !requested(raw.as_deref()) {
        return;
    }
    let intensity = parse_factor(raw.as_deref()).unwrap_or(1.0);
    let range_raw = std::env::var("LARP_SIREN_RANGE").ok();
    let f = Factors { intensity, range: parse_range(range_raw.as_deref(), intensity) };
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        if f.writes() {
            tracing::warn!("siren lights: not for this build, LARP_SIREN_LIGHTS does nothing");
        }
        return;
    }
    if !f.writes() {
        tracing::info!(
            value = raw.as_deref().unwrap_or(""),
            range = range_raw.as_deref().unwrap_or(""),
            "siren lights: LARP_SIREN_LIGHTS (and LARP_SIREN_RANGE) 1.0 or not a number, nothing is written"
        );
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
    FACTOR.store(f.intensity.to_bits(), Ordering::Relaxed);
    RANGE.store(f.range.to_bits(), Ordering::Relaxed);
    BASE.store(base, Ordering::Release);
    tracing::info!(
        factor = f.intensity,
        range = f.range,
        writes = f.writes(),
        all_arrays = all,
        "siren lights: memory scan armed (20 s, then 1, 3, 10, 20 and 40 min in the world until done, on a background thread)"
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
            let done = std::panic::catch_unwind(|| scan_attempt(base, number, factors())).unwrap_or(false);
            if done || number >= SCAN_AT_MS.len() {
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

/// Whether `at..at + len` is committed read-write memory.
fn writable(at: usize, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE,
        VirtualQuery,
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
        if p != PAGE_READWRITE && p != PAGE_EXECUTE_READWRITE {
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

/// Whose memory a region is, in the order the scan reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Class {
    /// Title reservations (`[4 GiB, 2^40)`), private: its heaps.
    TitleHeap,
    /// Title reservations showing physical pages (mapped views).
    TitleViews,
    /// The low 4 GiB: the title's 32-bit memory and some of the host's.
    Low4G,
    /// Above 2^40, private: the host's heap (also `XMemAllocDefault`).
    HostHeap,
    /// Above 2^40, mapped views.
    HostViews,
}

const CLASSES: [Class; 5] = [Class::TitleHeap, Class::TitleViews, Class::Low4G, Class::HostHeap, Class::HostViews];

/// The class of a region at `from` of `VirtualQuery` type `kind`.
fn classify(from: usize, kind: u32) -> Class {
    use windows_sys::Win32::System::Memory::MEM_PRIVATE;
    let private = kind == MEM_PRIVATE;
    match (from < LOW_4G, from < TITLE_TOP, private) {
        (true, _, _) => Class::Low4G,
        (false, true, true) => Class::TitleHeap,
        (false, true, false) => Class::TitleViews,
        (false, false, true) => Class::HostHeap,
        (false, false, false) => Class::HostViews,
    }
}

/// A private reservation of our own for the scan's copies (the chunk being
/// searched, the snapshots): the walk leaves it out, and releasing it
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

/// Sane and above zero.
fn positive(v: f32, hi: f32) -> bool {
    sane(v, 0.0, hi) && v > 0.0
}

fn name_ok(name: u64) -> bool {
    name == 0 || (name >= LOWEST as u64 && (name >> 47) == 0)
}

/// The record's light count, at most 20.
fn light_count(b: &[u8]) -> usize {
    (u32_at(b, LIGHT_COUNT_OFF) as usize).min(LIGHTS)
}

fn light(b: &[u8], l: usize) -> &[u8] {
    &b[LIGHTS_OFF + l * LIGHT_SIZE..LIGHTS_OFF + (l + 1) * LIGHT_SIZE]
}

/// The record's lights in use (the first `count` of the fixed array).
fn lights(b: &[u8]) -> impl Iterator<Item = &[u8]> {
    (0..light_count(b)).map(move |l| light(b, l))
}

/// The cheap test (a few loads, the most selective first) before
/// [`check_settings`]: zeroed memory fails at the id, constant fills at the
/// count.
fn cheap_candidate(r: &[u8]) -> bool {
    IDS.contains(&r[ID])
        && COUNTS.contains(&u32_at(r, LIGHT_COUNT_OFF))
        && BPM.contains(&u32_at(r, SEQUENCER_BPM))
        && r[MULTIPLES].iter().all(|m| HEAD_MULTIPLES.contains(m))
        && r[USE_REAL_LIGHTS_OFF] <= 1
        && positive(f32_at(r, TIME_MULTIPLIER), 100.0)
        && name_ok(u64_at(r, NAME_OFF))
}

/// `rotation` or `flashiness` (0x14 bytes).
fn motion_ok(m: &[u8]) -> bool {
    sane(f32_at(m, 0x00), -1.0e3, 1.0e3)
        && sane(f32_at(m, 0x04), -1.0e3, 1.0e3)
        && sane(f32_at(m, 0x08), -1.0e4, 1.0e4)
        && m[0x10] <= MAX_LIGHT_MULTIPLES
        && m[0x11] <= 1
        && m[0x12] <= 1
}

/// Checks one siren light in use (0x48 bytes).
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
    if !sane(f32_at(e, CORONA_INTENSITY), 0.0, MAX_INTENSITY)
        || !sane(f32_at(e, CORONA_SIZE), 0.0, 1.0e3)
        || !sane(f32_at(e, CORONA_PULL), -1.0e3, 1.0e3)
    {
        return Err("corona");
    }
    if !sane(f32_at(e, INTENSITY), 0.0, MAX_INTENSITY) {
        return Err("light intensity");
    }
    if e[LIGHT_GROUP] > MAX_LIGHT_GROUP {
        return Err("lightGroup");
    }
    Ok(())
}

/// A colour real data uses: full alpha (ARGB, alpha in the top byte) and
/// not black.
fn coloured(e: &[u8]) -> bool {
    let c = u32_at(e, COLOR);
    c >> 24 == 0xff && c & 0x00ff_ffff != 0
}

/// Checks one `sirenSettings` (0x5e8 bytes): every field the parser
/// declares, and what real data has.
fn check_settings(b: &[u8]) -> Result<(), &'static str> {
    if b.len() != SETTINGS_SIZE {
        return Err("size");
    }
    if !IDS.contains(&b[ID]) {
        return Err("id");
    }
    if !COUNTS.contains(&u32_at(b, LIGHT_COUNT_OFF)) {
        return Err("light count not 1..=20");
    }
    if !positive(f32_at(b, TIME_MULTIPLIER), 100.0) {
        return Err("timeMultiplier");
    }
    if !positive(f32_at(b, FALLOFF_MAX), MAX_FALLOFF) || !sane(f32_at(b, FALLOFF_EXPONENT), 0.0, 1.0e4) {
        return Err("falloff");
    }
    if !sane(f32_at(b, INNER_CONE), 0.0, 360.0) || !sane(f32_at(b, OUTER_CONE), 0.0, 360.0) {
        return Err("cone angles");
    }
    if !sane(f32_at(b, LIGHT_OFFSET), -1.0e3, 1.0e3) {
        return Err("lightOffset");
    }
    if !BPM.contains(&u32_at(b, SEQUENCER_BPM)) {
        return Err("sequencerBpm");
    }
    if !b[MULTIPLES].iter().all(|m| HEAD_MULTIPLES.contains(m)) {
        return Err("head/tail multiples");
    }
    if b[USE_REAL_LIGHTS_OFF] > 1 {
        return Err("useRealLights not a bool");
    }
    if !name_ok(u64_at(b, NAME_OFF)) {
        return Err("name pointer implausible");
    }
    let n = light_count(b);
    for e in lights(b) {
        check_light(e)?;
    }
    if lights(b).filter(|e| coloured(e)).count() * 2 < n {
        return Err("colours");
    }
    let sequenced = lights(b).any(|e| {
        u32_at(e, ROTATION + MOTION_SEQUENCER) != 0 || u32_at(e, FLASHINESS + MOTION_SEQUENCER) != 0
    });
    if !sequenced {
        return Err("sequencers");
    }
    if n >= 2 && lights(b).all(|e| e == light(b, 0)) {
        return Err("lights identical");
    }
    if (n..LIGHTS).any(|l| BOOLS.clone().any(|o| light(b, l)[o] > 1)) {
        return Err("unused light bools");
    }
    Ok(())
}

/// How much a valid record looks like real data, for the log's order:
/// lights in use, distinct lights, lit lights, a texture and a name.
fn strength(b: &[u8]) -> u32 {
    let mut distinct: Vec<&[u8]> = lights(b).collect();
    distinct.sort_unstable();
    distinct.dedup();
    let lit = lights(b).filter(|e| e[LIGHT_FLAG] == 1).count();
    let extras = 8 * u32::from(u32_at(b, TEXTURE_NAME) != 0) + 8 * u32::from(u64_at(b, NAME_OFF) != 0);
    (2 * light_count(b) + distinct.len() + lit) as u32 + extras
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

/// Groups addresses into runs of records `stride` apart, as (first address,
/// count), in address order (duplicates count once; records of other grids
/// do not break a run).
fn runs(addrs: &[usize], stride: usize) -> Vec<(usize, usize)> {
    let set: HashSet<usize> = addrs.iter().copied().collect();
    let mut starts: Vec<usize> =
        set.iter().copied().filter(|&a| a.checked_sub(stride).is_none_or(|p| !set.contains(&p))).collect();
    starts.sort_unstable();
    starts
        .into_iter()
        .map(|s| {
            let mut n = 1;
            while s.checked_add(n * stride).is_some_and(|a| set.contains(&a)) {
                n += 1;
            }
            (s, n)
        })
        .collect()
}

/// The most common distances between consecutive addresses (in address
/// order, up to `MAX_STRIDE`): (distance, times), most common first, at
/// most `top`; and how many distances were counted.
fn distances(addrs: &[usize], top: usize) -> (Vec<(usize, usize)>, usize) {
    let mut sorted = addrs.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut seen: HashMap<usize, usize> = HashMap::new();
    let mut total = 0;
    for w in sorted.windows(2) {
        let d = w[1] - w[0];
        if d <= MAX_STRIDE {
            *seen.entry(d).or_insert(0) += 1;
            total += 1;
        }
    }
    let mut out: Vec<(usize, usize)> = seen.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.truncate(top);
    (out, total)
}

/// A stride other than a record's size that the distances show: the most
/// common distance, as large as a record at least, 8-aligned, seen
/// `MIN_STRIDE_SEEN` times and for a quarter of all distances.
fn other_stride(top: &[(usize, usize)], total: usize) -> Option<usize> {
    let &(d, times) = top.first()?;
    (d != SETTINGS_SIZE
        && d >= SETTINGS_SIZE
        && d.is_multiple_of(ALIGN)
        && times >= MIN_STRIDE_SEEN
        && times * 4 >= total)
        .then_some(d)
}

/// Records `stride` apart, their bytes back to back (a snapshot).
#[derive(Clone, Copy, Debug)]
struct Run<'a> {
    start: usize,
    stride: usize,
    records: &'a [u8],
}

impl Run<'_> {
    fn count(&self) -> usize {
        self.records.len() / SETTINGS_SIZE
    }

    fn at(&self, i: usize) -> usize {
        self.start + i * self.stride
    }

    /// One past the last byte of the last record.
    fn end(&self) -> usize {
        self.at(self.count().saturating_sub(1)) + SETTINGS_SIZE
    }

    fn record(&self, i: usize) -> &[u8] {
        &self.records[i * SETTINGS_SIZE..(i + 1) * SETTINGS_SIZE]
    }

    fn all(&self) -> std::slice::ChunksExact<'_, u8> {
        self.records.chunks_exact(SETTINGS_SIZE)
    }
}

/// The runs of at least `MIN_RUN` valid records 0x5e8 apart in `buf` (the
/// bytes at address `base`), overlapping runs resolved by [`keep_best`], in
/// address order: the whole search on one buffer.
#[cfg(test)]
fn scan_buffer(buf: &[u8], base: usize) -> Vec<(usize, usize)> {
    let (found, _) = find_records(buf, base, usize::MAX);
    let long: Vec<Run> = runs(&found, SETTINGS_SIZE)
        .into_iter()
        .filter(|r| r.1 >= MIN_RUN)
        .map(|(s, n)| Run { start: s, stride: SETTINGS_SIZE, records: &buf[s - base..s - base + n * SETTINGS_SIZE] })
        .collect();
    keep_best(&long).into_iter().map(|i| (long[i].start, long[i].count())).collect()
}

/// Of runs that share bytes, only the one whose records validate the most
/// lights is kept: a real array read on a shifted grid can pass with a light
/// count of 1 taken from inside a light, but its records validate one light
/// where the real ones validate up to twenty. The indices kept, in order.
fn keep_best(runs: &[Run]) -> Vec<usize> {
    let score = |r: &Run| r.all().map(light_count).sum::<usize>();
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by(|&a, &b| score(&runs[b]).cmp(&score(&runs[a])).then(runs[a].start.cmp(&runs[b].start)));
    let mut kept: Vec<usize> = Vec::new();
    for i in order {
        let r = &runs[i];
        if kept.iter().all(|&k| r.end() <= runs[k].start || runs[k].end() <= r.start) {
            kept.push(i);
        }
    }
    kept.sort_unstable();
    kept
}

/// Joins runs (which must not overlap) of one array: the same stride, in
/// address order, at most `MAX_GAP` records apart on the same grid (records
/// that failed a check split an array into runs). Indices into `runs`, each
/// array's in address order.
fn join_arrays(runs: &[Run]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by_key(|&i| runs[i].start);
    let mut out: Vec<Vec<usize>> = Vec::new();
    // The last run's stride and where its next record would be.
    let mut last: Option<(usize, usize)> = None;
    for i in order {
        let r = &runs[i];
        let joins = last.is_some_and(|(stride, next)| {
            stride == r.stride
                && r.start >= next
                && (r.start - next).is_multiple_of(stride)
                && (r.start - next) / stride <= MAX_GAP
        });
        if joins && let Some(a) = out.last_mut() {
            a.push(i);
        } else {
            out.push(vec![i]);
        }
        last = Some((r.stride, r.at(r.count())));
    }
    out
}

/// Lit lights (in use, `light` set, intensity above zero) of a record.
fn lit_lights(b: &[u8]) -> usize {
    lights(b).filter(|e| e[LIGHT_FLAG] == 1 && f32_at(e, INTENSITY) > 0.0).count()
}

/// The same records (name pointers aside, which differ between copies).
fn same_content(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && a.chunks_exact(SETTINGS_SIZE)
            .zip(b.chunks_exact(SETTINGS_SIZE))
            .all(|(x, y)| x[..NAME_OFF] == y[..NAME_OFF])
}

/// One array: its runs in address order.
type Array<'a> = Vec<Run<'a>>;

/// The same runs (stride, place relative to the array's start, records).
fn same_array(a: &[Run], b: &[Run]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.stride == y.stride && x.start - a[0].start == y.start - b[0].start && same_content(x.records, y.records)
        })
}

fn array_records(a: &[Run]) -> usize {
    a.iter().map(Run::count).sum()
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
        if array_records(a) < MIN_RUN || !a.iter().any(|r| r.all().any(|rec| lit_lights(rec) > 0)) {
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

/// Whether single records (strong, in no array) are scaled one by one, from
/// their ids: `Err` says why not.
fn singles_verdict(ids: &[u8]) -> Result<(), String> {
    if ids.is_empty() {
        return Err("no strong single record".into());
    }
    if ids.len() > MAX_SINGLES {
        return Err(format!("{} strong single records, more than {MAX_SINGLES} (too many to trust)", ids.len()));
    }
    let distinct = ids.iter().collect::<HashSet<_>>().len();
    if distinct < MIN_DISTINCT_IDS {
        return Err(format!(
            "only {distinct} distinct ids among {} strong single records (at least {MIN_DISTINCT_IDS} wanted)",
            ids.len()
        ));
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

/// `min..max` of these values for the log (`-` for none).
fn min_max(values: impl IntoIterator<Item = f32>) -> String {
    let (lo, hi) = values.into_iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if lo > hi { "-".into() } else { format!("{lo:.1}..{hi:.1}") }
}

/// One run for the log.
fn describe(run: &Run) -> String {
    let s = stats(run.all());
    let lit_records = run.all().filter(|r| lights(r).any(|e| e[LIGHT_FLAG] == 1)).count();
    let mut ids: Vec<u8> = run.all().map(|r| r[ID]).collect();
    ids.sort_unstable();
    ids.dedup();
    let shown: Vec<u8> = ids.iter().copied().take(24).collect();
    let falloff = min_max(run.all().map(|r| f32_at(r, FALLOFF_MAX)));
    format!(
        "{:#x} x{} stride {:#x} (lit records {lit_records}, lit lights {}, intensity {:.3}..{:.3} mean {:.3}, corona {:.3}..{:.3}, {} distinct ids {shown:?}, lightFalloffMax {falloff})",
        run.start,
        run.count(),
        run.stride,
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
    /// The record's `lightFalloffMax` (light index 0 in keys and writes).
    FalloffMax,
}

impl Field {
    /// Where the field of light `light` lies in its record.
    fn offset_in(self, light: usize) -> usize {
        let entry = LIGHTS_OFF + light * LIGHT_SIZE;
        match self {
            Field::Intensity => entry + INTENSITY,
            Field::Corona => entry + CORONA_INTENSITY,
            Field::FalloffMax => FALLOFF_MAX,
        }
    }
}

/// (run address, record index, light index, field).
type Key = (usize, u32, u8, Field);

/// What was there (the original) and what was written, per key (f32 bits).
#[derive(Default)]
struct SideTable {
    seen: HashMap<Key, (u32, u32)>,
}

impl SideTable {
    /// The value to write for `current` under `key`, or `None` to leave it:
    /// a value equal to what was written stays; anything else is a new
    /// original, scaled by `factor` (to at most `cap`, never down) and
    /// remembered.
    fn scale(&mut self, key: Key, current: f32, factor: f32, cap: f32) -> Option<f32> {
        if factor <= 1.0 || !current.is_finite() {
            return None;
        }
        if let Some(&(_, written)) = self.seen.get(&key)
            && written == current.to_bits()
        {
            return None;
        }
        let new = (current * factor).min(cap).max(current);
        self.seen.insert(key, (current.to_bits(), new.to_bits()));
        (new.to_bits() != current.to_bits()).then_some(new)
    }
}

/// The writes for record `index` (bytes `rec`) of the run at `array`:
/// (light, field, value). Lit lights in use only; the record's
/// `lightFalloffMax` only when it has one.
fn plan_record(table: &mut SideTable, array: usize, index: usize, rec: &[u8], f: Factors) -> Vec<(usize, Field, f32)> {
    let corona_factor = f.intensity.sqrt();
    let key = |l: usize, field| (array, index as u32, l as u8, field);
    let mut out = Vec::new();
    if lights(rec).any(|e| e[LIGHT_FLAG] == 1)
        && let Some(v) = table.scale(key(0, Field::FalloffMax), f32_at(rec, FALLOFF_MAX), f.range, FALLOFF_CAP)
    {
        out.push((0, Field::FalloffMax, v));
    }
    for (l, e) in lights(rec).enumerate() {
        if e[LIGHT_FLAG] != 1 {
            continue;
        }
        if let Some(v) = table.scale(key(l, Field::Intensity), f32_at(e, INTENSITY), f.intensity, MAX_INTENSITY) {
            out.push((l, Field::Intensity, v));
        }
        if let Some(v) = table.scale(key(l, Field::Corona), f32_at(e, CORONA_INTENSITY), corona_factor, MAX_INTENSITY) {
            out.push((l, Field::Corona, v));
        }
    }
    out
}

/// One class's share of a walk.
#[derive(Debug, Default, Clone, Copy)]
struct ClassCost {
    regions: usize,
    region_bytes: u64,
    read_bytes: u64,
    records: usize,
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
    by_class: [ClassCost; 5],
}

/// One walk's state.
struct Walk {
    cost: Cost,
    found: Vec<(usize, Class)>,
    class: Class,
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
                self.cost.by_class[self.class as usize].read_bytes += new;
                let (found, candidates) = find_records(&buf[..want], at, CHUNK);
                self.cost.candidates += candidates;
                self.cost.records += found.len();
                self.cost.by_class[self.class as usize].records += found.len();
                for a in found {
                    if self.found.len() < MAX_ADDRS {
                        self.found.push((a, self.class));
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

/// The eligible regions outside the title's image and outside `skip` (our
/// scratch reservation's base): (from, to, class), in the order to read
/// them (class, then address).
fn list_regions(skip: usize, image: (usize, usize)) -> Vec<(usize, usize, Class)> {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut out = Vec::new();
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
            out.push((from, to, classify(from, info.Type)));
        }
        at = to;
    }
    out.sort_by_key(|&(from, _, class)| (class, from));
    out
}

/// Reads the regions in order until the budget ends.
fn walk_memory(regions: &[(usize, usize, Class)], buf: &mut [u8], walk: &mut Walk) {
    for &(from, to, class) in regions {
        walk.class = class;
        walk.cost.regions += 1;
        walk.cost.region_bytes += (to - from) as u64;
        let c = &mut walk.cost.by_class[class as usize];
        c.regions += 1;
        c.region_bytes += (to - from) as u64;
        if let Flow::Stop = walk.region(from, to, buf) {
            return;
        }
    }
}

/// Extends the run at `start` (`n` records `stride` apart) one record at a
/// time both ways while the next record validates.
fn extend(start: usize, n: usize, stride: usize, rec: &mut [u8]) -> (usize, usize) {
    let (mut s, mut n) = (start, n);
    for _ in 0..MAX_EXTEND {
        let Some(prev) = s.checked_sub(stride) else { break };
        if !(ptr_ok(prev) && read_into(prev, rec) && check_settings(rec).is_ok()) {
            break;
        }
        s = prev;
        n += 1;
    }
    for _ in 0..MAX_EXTEND {
        let Some(next) = s.checked_add(n * stride) else { break };
        if !(read_into(next, rec) && check_settings(rec).is_ok()) {
            break;
        }
        n += 1;
    }
    (s, n)
}

/// Reads the `n` records `stride` apart from `start` back to back into
/// `dst` (room for them checked by the caller), each checked again: `false`
/// if one cannot be read or no longer validates.
fn snapshot(start: usize, stride: usize, n: usize, dst: &mut [u8]) -> bool {
    (0..n).all(|i| {
        let d = &mut dst[i * SETTINGS_SIZE..(i + 1) * SETTINGS_SIZE];
        read_into(start + i * stride, d) && check_settings(d).is_ok()
    })
}

#[derive(Debug, Default)]
struct Applied {
    /// Runs with a record that still read as validated.
    runs: usize,
    records: usize,
    lights: usize,
    coronas: usize,
    changed: usize,
    failed: usize,
    not_writable: usize,
    /// `lightFalloffMax` written: before and after, per record.
    falloff_before: Vec<f32>,
    falloff_after: Vec<f32>,
}

/// Scales the lit lights (and the reach) of these runs, each record only if
/// it is writable and still reads as its snapshot.
fn apply(runs: &[Run], f: Factors) -> Applied {
    let mut table = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let mut done = Applied::default();
    let mut now = [0u8; SETTINGS_SIZE];
    for run in runs {
        let mut verified = false;
        for i in 0..run.count() {
            let at = run.at(i);
            let rec = run.record(i);
            if !writable(at, SETTINGS_SIZE) {
                done.not_writable += 1;
                continue;
            }
            if !read_into(at, &mut now) || now[..] != *rec {
                done.changed += 1;
                continue;
            }
            verified = true;
            let writes = plan_record(&mut table, run.start, i, rec, f);
            if writes.is_empty() {
                continue;
            }
            done.records += 1;
            for (l, field, v) in writes {
                if !write_f32(at + field.offset_in(l), v) {
                    done.failed += 1;
                    continue;
                }
                match field {
                    Field::Intensity => done.lights += 1,
                    Field::Corona => done.coronas += 1,
                    Field::FalloffMax => {
                        done.falloff_before.push(f32_at(rec, FALLOFF_MAX));
                        done.falloff_after.push(v);
                    }
                }
            }
        }
        done.runs += usize::from(verified);
    }
    done
}

/// A valid record found by the walk, read again.
struct Found {
    at: usize,
    class: Class,
    id: u8,
    count: usize,
    lit: usize,
    min_i: f32,
    max_i: f32,
    strength: u32,
}

/// Scales `runs` (or says that factor 1.0 writes nothing) and logs it:
/// `true` when done (something scaled, or nothing left to scale).
fn scale_and_log(number: usize, what: &str, runs: &[Run], f: Factors) -> bool {
    if !f.writes() {
        tracing::info!(scan = number, "siren lights: found {what}, LARP_SIREN_LIGHTS and LARP_SIREN_RANGE are 1.0 so nothing is scaled");
        return true;
    }
    let done = apply(runs, f);
    let (before, after) = (min_max(done.falloff_before.iter().copied()), min_max(done.falloff_after.iter().copied()));
    tracing::info!(
        scan = number,
        runs = done.runs,
        records = done.records,
        entries = done.lights,
        coronas = done.coronas,
        falloffs = done.falloff_after.len(),
        factor = f.intensity,
        corona_factor = f.intensity.sqrt(),
        range = f.range,
        changed = done.changed,
        failed = done.failed,
        not_writable = done.not_writable,
        "siren lights: scaled {} records ({} lit entries) by {}, reach by {} (lightFalloffMax {before} -> {after}): {what}",
        done.records,
        done.lights,
        f.intensity,
        f.range
    );
    tracing::info!(
        "siren lights: vehicles hold only a siren settings id, so they should read these records live; if the title copies them per vehicle at spawn, only vehicles created from now on change"
    );
    // Records that changed under the scan are looked at again by the next one.
    done.records > 0 || (done.runs > 0 && done.changed == 0)
}

/// One scan (on its own thread): `true` when done (scaled, or nothing to
/// write at factor 1.0), so no further scan runs.
fn scan_attempt(base: usize, number: usize, factor: Factors) -> bool {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    const MIB: u64 = 1 << 20;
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
    let (snap_runs, snap_singles) = snap.split_at_mut(SNAPSHOT_CAP / 2);
    let regions = list_regions(skip, image);
    let mut walk = Walk {
        cost: Cost::default(),
        found: Vec::new(),
        class: Class::TitleHeap,
        deadline: started + MAX_SCAN,
        chunks: 0,
        region_read: 0,
        region_ns: 0,
    };
    walk_memory(&regions, buf, &mut walk);
    let walk_ms = started.elapsed().as_millis() as u64;

    // Every valid record read again (memory may have moved on).
    let mut rec = [0u8; SETTINGS_SIZE];
    let mut found: Vec<Found> = Vec::new();
    for &(at, class) in &walk.found {
        if !read_into(at, &mut rec) || check_settings(&rec).is_err() {
            continue;
        }
        let s = stats([rec.as_slice()]);
        found.push(Found {
            at,
            class,
            id: rec[ID],
            count: light_count(&rec),
            lit: lit_lights(&rec),
            min_i: s.min_i,
            max_i: s.max_i,
            strength: strength(&rec),
        });
    }
    let addrs: Vec<usize> = found.iter().map(|f| f.at).collect();
    let (top_distances, distance_total) = distances(&addrs, DISTANCES_LOGGED);
    let stride = other_stride(&top_distances, distance_total);

    // Runs 0x5e8 apart, and at another stride if the distances show one.
    let mut long: Vec<(usize, usize, usize)> = Vec::new();
    for s in std::iter::once(SETTINGS_SIZE).chain(stride) {
        for (start, n) in runs(&addrs, s).into_iter().filter(|r| r.1 >= MIN_RUN) {
            let (start, n) = extend(start, n, s, &mut rec);
            long.push((start, n, s));
        }
    }
    long.sort_unstable();
    long.dedup();
    long.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut placed: Vec<(usize, usize, usize, usize)> = Vec::new();
    let (mut off, mut changed, mut over_cap) = (0usize, 0usize, 0usize);
    for &(start, n, s) in &long {
        let len = n * SETTINGS_SIZE;
        if off + len > snap_runs.len() {
            over_cap += 1;
            continue;
        }
        if !snapshot(start, s, n, &mut snap_runs[off..off + len]) {
            changed += 1;
            continue;
        }
        placed.push((start, s, off, len));
        off += len;
    }
    let snap_runs = &*snap_runs;
    let all_runs: Vec<Run> =
        placed.iter().map(|&(start, stride, o, l)| Run { start, stride, records: &snap_runs[o..o + l] }).collect();
    let kept: Vec<Run> = keep_best(&all_runs).into_iter().map(|i| all_runs[i]).collect();
    let overlapping = all_runs.len() - kept.len();
    let arrays: Vec<Array> = join_arrays(&kept).iter().map(|idx| idx.iter().map(|&k| kept[k]).collect()).collect();
    let in_arrays: HashSet<usize> = kept.iter().flat_map(|r| (0..r.count()).map(|i| r.at(i))).collect();

    let c = &walk.cost;
    let classes: Vec<String> = CLASSES
        .iter()
        .map(|&k| {
            let b = &c.by_class[k as usize];
            format!(
                "{k:?} {} regions {} MB, read {} MB, {} records",
                b.regions,
                b.region_bytes / MIB,
                b.read_bytes / MIB,
                b.records
            )
        })
        .collect();
    tracing::info!(
        scan = number,
        regions = c.regions,
        listed = regions.len(),
        region_mb = c.region_bytes / MIB,
        read_mb = c.read_bytes / MIB,
        not_resident_mb = c.not_resident / MIB,
        failed_reads = c.failed_reads,
        slow_regions = c.slow_regions,
        candidates = c.candidates,
        records = c.records,
        still_valid = found.len(),
        dropped = c.dropped,
        runs = all_runs.len(),
        overlapping,
        arrays = arrays.len(),
        changed,
        over_cap,
        truncated = c.truncated,
        walk_ms,
        ms = started.elapsed().as_millis() as u64,
        by_class = %classes.join("; "),
        "siren lights: scan {number} cost"
    );
    let shown: Vec<String> = top_distances.iter().map(|&(d, n)| format!("{d:#x}x{n}")).collect();
    tracing::info!(
        scan = number,
        counted = distance_total,
        top = %shown.join(", "),
        other_stride = %stride.map_or("none".to_string(), |s| format!("{s:#x}")),
        "siren lights: scan {number} distances between consecutive valid records"
    );
    let mut strongest: Vec<&Found> = found.iter().collect();
    strongest.sort_by(|a, b| b.strength.cmp(&a.strength).then(a.at.cmp(&b.at)));
    for (k, f) in strongest.iter().take(STRONG_LOGGED).enumerate() {
        tracing::info!(
            scan = number,
            "siren lights: strong record {k}: {:#x} {:?} id {} lights {} lit {} intensity {:.3}..{:.3} strength {}{}",
            f.at,
            f.class,
            f.id,
            f.count,
            f.lit,
            f.min_i,
            f.max_i,
            f.strength,
            if in_arrays.contains(&f.at) { " (in an array)" } else { "" }
        );
    }
    let mut by_size: Vec<usize> = (0..arrays.len()).collect();
    by_size.sort_by_key(|&i| std::cmp::Reverse(array_records(&arrays[i])));
    for &i in by_size.iter().take(ARRAYS_LOGGED) {
        let a = &arrays[i];
        let parts: Vec<String> = a.iter().map(describe).collect();
        tracing::info!(
            scan = number,
            "siren lights: array {i}: {} records in {} runs: {}",
            array_records(a),
            a.len(),
            parts.join("; ")
        );
    }
    let name = |i: usize| format!("{:#x}x{}", arrays[i][0].start, array_records(&arrays[i]));

    match decide(&arrays) {
        Decision::Scale(idx) => {
            let what = format!("the siren settings array {}", idx.iter().map(|&i| name(i)).collect::<Vec<_>>().join("="));
            let targets: Vec<Run> = idx.iter().flat_map(|&i| arrays[i].iter().copied()).collect();
            return scale_and_log(number, &what, &targets, factor);
        }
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
            let what = format!("{} different arrays (LARP_SIREN_LIGHTS_ALL_ARRAYS) {}", groups.len(), listed.join(", "));
            let targets: Vec<Run> = groups.iter().flatten().flat_map(|&i| arrays[i].iter().copied()).collect();
            return scale_and_log(number, &what, &targets, factor);
        }
        Decision::Nothing => {}
    }

    // No array: strong single records (a lit light, in no run) allocated one by one?
    let singles: Vec<&Found> = found.iter().filter(|f| f.lit > 0 && !in_arrays.contains(&f.at)).collect();
    let ids: Vec<u8> = singles.iter().map(|f| f.id).collect();
    if let Err(why) = singles_verdict(&ids) {
        tracing::info!(
            scan = number,
            records = c.records,
            still_valid = found.len(),
            runs = all_runs.len(),
            read_mb = c.read_bytes / MIB,
            truncated = c.truncated,
            "siren lights: scan found no siren settings array (no run of 2+ valid records with a lit light), nothing is scaled: {why}"
        );
        return false;
    }
    let mut placed: Vec<(usize, usize)> = Vec::new();
    let mut moved = 0usize;
    for (k, f) in singles.iter().enumerate() {
        let o = k * SETTINGS_SIZE;
        if snapshot(f.at, SETTINGS_SIZE, 1, &mut snap_singles[o..o + SETTINGS_SIZE]) {
            placed.push((f.at, o));
        } else {
            moved += 1;
        }
    }
    let snap_singles = &*snap_singles;
    let targets: Vec<Run> = placed
        .iter()
        .map(|&(at, o)| Run { start: at, stride: SETTINGS_SIZE, records: &snap_singles[o..o + SETTINGS_SIZE] })
        .collect();
    let distinct = ids.iter().collect::<HashSet<_>>().len();
    let what = format!(
        "{} single records allocated one by one ({distinct} distinct ids, {moved} changed before the snapshot)",
        targets.len()
    );
    scale_and_log(number, &what, &targets, factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid record: light count `count`, `lit` = (light, intensity, corona intensity).
    fn record(id: u8, count: u32, lit: &[(usize, f32, f32)]) -> Vec<u8> {
        let mut b = vec![0u8; SETTINGS_SIZE];
        b[ID] = id;
        put_f32(&mut b, TIME_MULTIPLIER, 1.0);
        put_f32(&mut b, FALLOFF_MAX, 50.0);
        put_f32(&mut b, FALLOFF_EXPONENT, 8.0);
        put_f32(&mut b, INNER_CONE, 30.0);
        put_f32(&mut b, OUTER_CONE, 60.0);
        b[TEXTURE_NAME..TEXTURE_NAME + 4].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        b[SEQUENCER_BPM..SEQUENCER_BPM + 4].copy_from_slice(&220u32.to_le_bytes());
        b[0x24..0x28].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        for m in MULTIPLES {
            b[m] = 1;
        }
        b[LIGHT_COUNT_OFF..LIGHT_COUNT_OFF + 4].copy_from_slice(&count.to_le_bytes());
        for l in 0..LIGHTS {
            let e = LIGHTS_OFF + l * LIGHT_SIZE;
            put_f32(&mut b, e + INTENSITY, 0.5);
            b[e + COLOR..e + COLOR + 4].copy_from_slice(&0xffff_0000u32.to_le_bytes());
            put_f32(&mut b, e + ROTATION + 4, 0.25 * l as f32);
            b[e + ROTATION + MOTION_SEQUENCER..e + ROTATION + MOTION_SEQUENCER + 4]
                .copy_from_slice(&0xaaaa_5555u32.to_le_bytes());
            b[e + ROTATION + 0x10] = 1;
            put_f32(&mut b, e + FLASHINESS, std::f32::consts::PI);
            put_f32(&mut b, e + CORONA_PULL, 0.15);
            b[e + LIGHT_GROUP + 1] = 200;
        }
        for &(l, i, c) in lit {
            let e = LIGHTS_OFF + l * LIGHT_SIZE;
            b[e + LIGHT_FLAG] = 1;
            put_f32(&mut b, e + INTENSITY, i);
            put_f32(&mut b, e + CORONA_INTENSITY, c);
        }
        b
    }

    fn put_f32(b: &mut [u8], off: usize, v: f32) {
        b[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn put_u32(b: &mut [u8], off: usize, v: u32) {
        b[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// A run over owned bytes.
    fn run(start: usize, stride: usize, records: &[u8]) -> Run<'_> {
        Run { start, stride, records }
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
    fn sirens_range_defaults_to_the_intensity_factor_and_clamps() {
        assert_eq!(parse_range(None, 2.0), 2.0);
        assert_eq!(parse_range(Some(""), 2.0), 2.0);
        assert_eq!(parse_range(Some("abc"), 2.5), 2.5);
        assert_eq!(parse_range(Some("inf"), 2.0), 2.0);
        assert_eq!(parse_range(None, 1.0), 1.0);
        assert_eq!(parse_range(Some("1"), 3.0), 1.0);
        assert_eq!(parse_range(Some("0.5"), 3.0), 1.0);
        assert_eq!(parse_range(Some(" 3 "), 1.0), 3.0);
        assert_eq!(parse_range(Some("9"), 2.0), MAX_RANGE);
        assert!(!Factors { intensity: 1.0, range: 1.0 }.writes());
        assert!(Factors { intensity: 1.0, range: 2.0 }.writes());
        assert!(Factors { intensity: 2.0, range: 1.0 }.writes());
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
        assert!(positive(1.0, 2.0));
        assert!(!positive(0.0, 2.0));
        assert!(!positive(-1.0, 2.0));
    }

    #[test]
    fn sirens_settings_checks() {
        let good = record(7, 20, &[(0, 2.0, 1.5)]);
        assert_eq!(check_settings(&good), Ok(()));
        assert!(cheap_candidate(&good));
        assert_eq!(check_settings(&good[1..]), Err("size"));
        let cases: &[(&str, fn(&mut [u8]))] = &[
            ("id", |b: &mut [u8]| b[ID] = 0),
            ("id", |b: &mut [u8]| b[ID] = 0xff),
            ("light count not 1..=20", |b: &mut [u8]| put_u32(b, LIGHT_COUNT_OFF, 21)),
            ("light count not 1..=20", |b: &mut [u8]| put_u32(b, LIGHT_COUNT_OFF, 0)),
            ("timeMultiplier", |b: &mut [u8]| put_f32(b, TIME_MULTIPLIER, 0.0)),
            ("falloff", |b: &mut [u8]| put_f32(b, FALLOFF_MAX, 0.0)),
            ("cone angles", |b: &mut [u8]| put_f32(b, INNER_CONE, f32::NAN)),
            ("lightOffset", |b: &mut [u8]| put_f32(b, LIGHT_OFFSET, 5.0e3)),
            ("sequencerBpm", |b: &mut [u8]| put_u32(b, SEQUENCER_BPM, 0)),
            ("sequencerBpm", |b: &mut [u8]| put_u32(b, SEQUENCER_BPM, 0x4000_0000)),
            ("head/tail multiples", |b: &mut [u8]| b[MULTIPLES.start + 2] = 0),
            ("useRealLights not a bool", |b: &mut [u8]| b[USE_REAL_LIGHTS_OFF] = 7),
            ("name pointer implausible", |b: &mut [u8]| b[NAME_OFF + 7] = 0xff),
            ("light bools not 0/1", |b: &mut [u8]| b[LIGHTS_OFF + 3 * LIGHT_SIZE + 0x46] = 2),
            ("light bools not 0/1", |b: &mut [u8]| b[LIGHTS_OFF + 3 * LIGHT_SIZE + CORONA_FACE_CAMERA] = 9),
            ("rotation", |b: &mut [u8]| b[LIGHTS_OFF + ROTATION + 0x11] = 3),
            ("flashiness", |b: &mut [u8]| put_f32(b, LIGHTS_OFF + LIGHT_SIZE + FLASHINESS + 8, f32::from_bits(7))),
            ("lightGroup", |b: &mut [u8]| b[LIGHTS_OFF + LIGHT_GROUP] = 200),
            ("light intensity", |b: &mut [u8]| put_f32(b, LIGHTS_OFF + 2 * LIGHT_SIZE + INTENSITY, -1.0)),
            // Colours without alpha: not how real data is written.
            (
                "colours",
                |b: &mut [u8]| {
                    for l in 0..LIGHTS {
                        put_u32(b, LIGHTS_OFF + l * LIGHT_SIZE + COLOR, 0x00ff_0000);
                    }
                },
            ),
            (
                "sequencers",
                |b: &mut [u8]| {
                    for l in 0..LIGHTS {
                        put_u32(b, LIGHTS_OFF + l * LIGHT_SIZE + ROTATION + MOTION_SEQUENCER, 0);
                    }
                },
            ),
            (
                "lights identical",
                |b: &mut [u8]| {
                    let first = b[LIGHTS_OFF..LIGHTS_OFF + LIGHT_SIZE].to_vec();
                    for l in 1..LIGHTS {
                        b[LIGHTS_OFF + l * LIGHT_SIZE..LIGHTS_OFF + (l + 1) * LIGHT_SIZE].copy_from_slice(&first);
                    }
                },
            ),
        ];
        for (want, change) in cases {
            let mut bad = good.clone();
            change(&mut bad);
            assert_eq!(check_settings(&bad), Err(*want), "{want}");
        }
        // Half the lights coloured is enough.
        let mut half = good.clone();
        for l in 0..LIGHTS / 2 {
            put_u32(&mut half, LIGHTS_OFF + l * LIGHT_SIZE + COLOR, 0);
        }
        assert_eq!(check_settings(&half), Ok(()));
        // Lights past the count are not checked beyond their bools.
        let mut short = record(8, 2, &[(1, 2.0, 1.0)]);
        put_f32(&mut short, LIGHTS_OFF + 5 * LIGHT_SIZE + INTENSITY, f32::NAN);
        assert_eq!(check_settings(&short), Ok(()));
        assert_eq!(lights(&short).count(), 2);
        short[LIGHTS_OFF + 5 * LIGHT_SIZE + 0x42] = 0x7f;
        assert_eq!(check_settings(&short), Err("unused light bools"));
        // Zeroed and constant-filled memory fails the cheap test.
        let mut zeros = vec![0u8; SETTINGS_SIZE];
        zeros[LIGHT_COUNT_OFF] = 20;
        assert!(!cheap_candidate(&zeros));
        assert!(check_settings(&zeros).is_err());
        for fill in [0x01u8, 0x05, 0x14, 0x3f, 0xff] {
            let filled = vec![fill; SETTINGS_SIZE];
            assert!(!cheap_candidate(&filled), "{fill:#x}");
            assert!(check_settings(&filled).is_err(), "{fill:#x}");
        }
    }

    #[test]
    fn sirens_strength_orders_richer_records_first() {
        let rich = record(1, 20, &[(0, 2.0, 1.0), (1, 2.0, 1.0)]);
        let mut poor = record(2, 4, &[]);
        poor[TEXTURE_NAME..TEXTURE_NAME + 4].fill(0);
        assert!(strength(&rich) > strength(&poor));
        // 20 lights, 20 distinct, 2 lit, a texture: 40 + 20 + 2 + 8.
        assert_eq!(strength(&rich), 70);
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
        assert_eq!(lit_lights(&b), 2);
        assert_eq!(lit_lights(&c), 0);
    }

    #[test]
    fn sirens_regions_eligible_and_classed() {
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
        assert_eq!(classify(0x2_0000_0000, MEM_PRIVATE), Class::TitleHeap);
        assert_eq!(classify(0xff_0000_0000, MEM_MAPPED), Class::TitleViews);
        assert_eq!(classify(0x7fff_0000, MEM_PRIVATE), Class::Low4G);
        assert_eq!(classify(0x7fff_0000, MEM_MAPPED), Class::Low4G);
        assert_eq!(classify(0x1f0_0000_0000, MEM_PRIVATE), Class::HostHeap);
        assert_eq!(classify(0x1f0_0000_0000, MEM_MAPPED), Class::HostViews);
        // The title's memory is read first.
        let mut v = CLASSES.to_vec();
        v.reverse();
        v.sort();
        assert_eq!(v, CLASSES.to_vec());
        assert_eq!(CLASSES.iter().map(|&k| k as usize).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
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
        let recs: Vec<Vec<u8>> =
            (1..=5u8).map(|i| record(i, 20, &[(usize::from(i), 1.0 + f32::from(i), 2.0)])).collect();
        let base = 0x7_0000_0000usize;
        let at = 0x3008;
        let buf = buffer(0x8000 + 5 * SETTINGS_SIZE, at, &recs);
        assert_eq!(scan_buffer(&buf, base), vec![(base + at, 5)]);
        // A single record is no run.
        let buf1 = buffer(0x4000, 0x1000, &recs[..1]);
        assert!(scan_buffer(&buf1, base).is_empty());
        let (found, candidates) = find_records(&buf1, base, usize::MAX);
        assert_eq!(found, vec![base + 0x1000]);
        assert!(candidates >= 1);
        // The noise alone has no candidate at all.
        let noise = buffer(0x4_0000, 0, &[]);
        assert_eq!(find_records(&noise, base, usize::MAX), (vec![], 0));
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
    fn sirens_runs_group_records_at_a_stride() {
        let s = SETTINGS_SIZE;
        let a = 0x10_0000usize;
        let b = 0x20_0000usize;
        let c = 0x30_0000usize;
        let got = runs(&[a + 2 * s, a, a + s, b, b, c + s, c + 3 * s], s);
        assert_eq!(got, vec![(a, 3), (b, 1), (c + s, 1), (c + 3 * s, 1)]);
        assert!(runs(&[], s).is_empty());
        // No overflow at the top of the address space.
        assert_eq!(runs(&[usize::MAX - 4, usize::MAX], s), vec![(usize::MAX - 4, 1), (usize::MAX, 1)]);
        // A record 8 bytes over does not break the run beside it.
        assert_eq!(runs(&[a, a + 8, a + s], s), vec![(a, 2), (a + 8, 1)]);
        // Another stride.
        assert_eq!(runs(&[a, a + 0x800, a + 0x1000, b], 0x800), vec![(a, 3), (b, 1)]);
    }

    #[test]
    fn sirens_distances_show_a_stride() {
        let a = 0x10_0000usize;
        // Records inside 0x700-byte elements, and two strays.
        let mut addrs: Vec<usize> = (0..10).map(|i| a + i * 0x700).collect();
        addrs.push(a + 0x80_0000);
        addrs.push(a + 0x80_0000 + 0x8000);
        let (top, total) = distances(&addrs, 8);
        // The 0x8000 gap is counted, the 8 MiB one is too far apart.
        assert_eq!(total, 10);
        assert_eq!(top[0], (0x700, 9));
        assert_eq!(other_stride(&top, total), Some(0x700));
        // The record's own size is not "other".
        let plain: Vec<usize> = (0..10).map(|i| a + i * SETTINGS_SIZE).collect();
        let (top, total) = distances(&plain, 8);
        assert_eq!(other_stride(&top, total), None);
        // Scattered records: no stride.
        let scattered = [a, a + 0x1230, a + 0x5000, a + 0x9a08, a + 0xf000];
        let (top, total) = distances(&scattered, 8);
        assert_eq!(other_stride(&top, total), None);
        assert_eq!(distances(&[], 8), (vec![], 0));
        // Smaller than a record: records cannot sit that close.
        assert_eq!(other_stride(&[(0x100, 50)], 50), None);
    }

    #[test]
    fn sirens_overlapping_runs_keep_the_real_grid() {
        let real: Vec<u8> = (1..=3u8).map(|i| record(i, 20, &[(0, 2.0, 1.0)])).collect::<Vec<_>>().concat();
        let shifted: Vec<u8> = (1..=3u8).map(|i| record(i, 1, &[(0, 2.0, 1.0)])).collect::<Vec<_>>().concat();
        let far: Vec<u8> = (1..=2u8).map(|i| record(i, 1, &[(0, 2.0, 1.0)])).collect::<Vec<_>>().concat();
        let a = 0x10_0000usize;
        let s = SETTINGS_SIZE;
        // The shifted reading starts before the real array and overlaps it.
        let rs = [run(a - 0x38, s, &shifted), run(a, s, &real), run(a + 0x10_0000, s, &far)];
        assert_eq!(keep_best(&rs), vec![1, 2]);
        // Runs that only touch both stay.
        let touching = [run(a, s, &real), run(a + real.len(), s, &shifted)];
        assert_eq!(keep_best(&touching), vec![0, 1]);
        assert!(keep_best(&[]).is_empty());
        // A strided run covers from its first record to the end of its last.
        let strided = run(a, 0x1000, &real);
        assert_eq!(strided.end(), a + 0x2000 + s);
        assert_eq!(strided.at(1), a + 0x1000);
    }

    #[test]
    fn sirens_runs_join_into_arrays_across_small_gaps() {
        let two: Vec<u8> = [record(1, 20, &[(0, 2.0, 1.0)]), record(2, 20, &[(0, 2.0, 1.0)])].concat();
        let s = SETTINGS_SIZE;
        let a = 0x10_0000usize;
        let b = 0x40_0000usize;
        let rs = [
            run(b, s, &two),
            // Two records failed between these: one array.
            run(a + 4 * s, s, &two),
            run(a, s, &two),
            // Five records apart: another array.
            run(a + 11 * s, s, &two),
            // Off the grid: another array.
            run(a + 13 * s + 8, s, &two),
            // Another stride right after: another array.
            run(a + 15 * s + 8, 0x1000, &two),
        ];
        assert_eq!(join_arrays(&rs), vec![vec![2, 1], vec![3], vec![4], vec![5], vec![0]]);
        assert!(join_arrays(&[]).is_empty());
    }

    #[test]
    fn sirens_decide_one_array_copies_or_several() {
        let s = SETTINGS_SIZE;
        let one: Vec<u8> = [record(1, 20, &[(0, 2.0, 1.0)]), record(2, 20, &[(1, 3.0, 1.0)])].concat();
        let mut copy = one.clone();
        // Copies may differ in their name pointers only.
        copy[NAME_OFF] = 0x40;
        copy[NAME_OFF + 2] = 0x10;
        let other: Vec<u8> = [record(5, 20, &[(0, 1.0, 1.0)]), record(6, 20, &[(0, 1.0, 1.0)])].concat();
        let unlit: Vec<u8> = [record(8, 20, &[]), record(9, 20, &[])].concat();
        let single = record(3, 20, &[(0, 2.0, 1.0)]);
        let arr = |at: usize, records: &'static [u8]| vec![run(at, s, records)];
        let leak = |v: &Vec<u8>| -> &'static [u8] { Box::leak(v.clone().into_boxed_slice()) };
        let (one_, copy_, other_, unlit_, single_) = (leak(&one), leak(&copy), leak(&other), leak(&unlit), leak(&single));
        assert_eq!(decide(&[]), Decision::Nothing);
        assert_eq!(decide(&[arr(0x1000, unlit_), arr(0x9000, single_)]), Decision::Nothing);
        assert_eq!(decide(&[arr(0x1000, unlit_), arr(0x9000, one_)]), Decision::Scale(vec![1]));
        assert_eq!(
            decide(&[arr(0x1000, one_), arr(0x9000, copy_), arr(0x20000, single_)]),
            Decision::Scale(vec![0, 1])
        );
        assert_eq!(
            decide(&[arr(0x1000, one_), arr(0x9000, other_), arr(0x20000, copy_)]),
            Decision::Ambiguous(vec![vec![0, 2], vec![1]])
        );
        // Same records but a different intensity: different content.
        let mut changed = one.clone();
        put_f32(&mut changed, LIGHTS_OFF + INTENSITY, 2.5);
        assert!(matches!(decide(&[arr(0x1000, one_), arr(0x9000, leak(&changed))]), Decision::Ambiguous(_)));
        // The same records at another stride: another array.
        assert!(matches!(decide(&[arr(0x1000, one_), vec![run(0x9000, 0x1000, copy_)]]), Decision::Ambiguous(_)));
        // An array split by a record that failed: one array of two runs; its
        // copy matches only with the same gap.
        let split = vec![run(0x1000, s, one_), run(0x1000 + 3 * s, s, other_)];
        let split_copy = vec![run(0x50000, s, copy_), run(0x50000 + 3 * s, s, other_)];
        let wider = vec![run(0x90000, s, one_), run(0x90000 + 4 * s, s, other_)];
        assert_eq!(decide(&[split.clone(), split_copy]), Decision::Scale(vec![0, 1]));
        assert!(matches!(decide(&[split, wider]), Decision::Ambiguous(_)));
        let d = describe(&run(0x1000, s, one_));
        assert!(d.starts_with("0x1000 x2 stride 0x5e8 (lit records 2, lit lights 2"), "{d}");
        assert!(d.contains("2 distinct ids [1, 2]"), "{d}");
    }

    #[test]
    fn sirens_singles_need_many_distinct_ids() {
        assert!(singles_verdict(&[]).unwrap_err().contains("no strong single"));
        assert!(singles_verdict(&[1, 2, 3, 4, 5, 6, 7]).unwrap_err().contains("only 7 distinct ids"));
        assert!(singles_verdict(&[1, 1, 2, 2, 3, 3, 4, 4, 5, 5]).unwrap_err().contains("only 5 distinct ids among 10"));
        assert_eq!(singles_verdict(&[1, 2, 3, 4, 5, 6, 7, 8]), Ok(()));
        assert_eq!(singles_verdict(&[1, 2, 3, 4, 5, 6, 7, 8, 8, 8]), Ok(()));
        let many: Vec<u8> = (0..=MAX_SINGLES).map(|i| (i % 250) as u8 + 1).collect();
        assert!(singles_verdict(&many).unwrap_err().contains("more than 1024"));
    }

    #[test]
    fn sirens_scaling_is_idempotent_and_keyed_by_address_and_record() {
        let intensity = |i: f32| Factors { intensity: i, range: 1.0 };
        let mut t = SideTable::default();
        let array = 0x5_0000_0000usize;
        let mut recs = vec![record(3, 20, &[(0, 2.0, 4.0)]), record(3, 20, &[(1, 1.0, 1.0)])];
        let mut writes = Vec::new();
        for (i, r) in recs.iter().enumerate() {
            writes.push(plan_record(&mut t, array, i, r, intensity(2.25)));
        }
        // Only lit lights: one light and one corona per record; corona by
        // sqrt(factor); range 1 leaves lightFalloffMax.
        assert_eq!(writes.iter().map(Vec::len).sum::<usize>(), 4);
        for (r, w) in recs.iter_mut().zip(&writes) {
            for &(l, f, v) in w {
                put_f32(r, f.offset_in(l), v);
            }
        }
        assert_eq!(f32_at(&recs[0], FALLOFF_MAX), 50.0);
        let e0 = LIGHTS_OFF;
        assert_eq!(f32_at(&recs[0], e0 + INTENSITY), 4.5);
        assert_eq!(f32_at(&recs[0], e0 + CORONA_INTENSITY), 6.0);
        // An unlit light keeps its 0.5.
        assert_eq!(f32_at(&recs[0], LIGHTS_OFF + 2 * LIGHT_SIZE + INTENSITY), 0.5);
        // A rescan of the same array changes nothing, and the originals are kept.
        for (i, r) in recs.iter().enumerate() {
            assert!(plan_record(&mut t, array, i, r, intensity(2.25)).is_empty());
        }
        assert_eq!(t.seen[&(array, 0, 0, Field::Intensity)], (2.0f32.to_bits(), 4.5f32.to_bits()));
        // The same records at another address are another array (a copy).
        assert_eq!(plan_record(&mut t, array + 0x10_0000, 0, &record(3, 20, &[(0, 2.0, 4.0)]), intensity(2.25)).len(), 2);
        // A reload puts original values back: scaled once more, not compounded.
        let reloaded = record(3, 20, &[(0, 2.0, 4.0)]);
        let w = plan_record(&mut t, array, 0, &reloaded, intensity(2.25));
        assert_eq!(w, vec![(0, Field::Intensity, 4.5), (0, Field::Corona, 6.0)]);
        // Factor 1 writes nothing.
        let mut t1 = SideTable::default();
        assert!(plan_record(&mut t1, array, 0, &record(1, 20, &[(0, 2.0, 1.0)]), intensity(1.0)).is_empty());
        // A lit light past the count is not written (nor, with no lit light
        // in use, the record's reach).
        let both = Factors { intensity: 2.0, range: 2.0 };
        assert!(plan_record(&mut t1, array, 0, &record(1, 2, &[(4, 2.0, 1.0)]), both).is_empty());
    }

    #[test]
    fn sirens_range_scales_the_falloff_once_and_capped() {
        let array = 0x5_0000_0000usize;
        fn apply_to(r: &mut [u8], w: &[(usize, Field, f32)]) {
            for &(l, f, v) in w {
                put_f32(r, f.offset_in(l), v);
            }
        }
        // Range only: lightFalloffMax 50 -> 125, intensities and the
        // exponent and cones untouched.
        let mut t = SideTable::default();
        let range = Factors { intensity: 1.0, range: 2.5 };
        let mut r = record(3, 20, &[(0, 2.0, 4.0)]);
        let w = plan_record(&mut t, array, 0, &r, range);
        assert_eq!(w, vec![(0, Field::FalloffMax, 125.0)]);
        apply_to(&mut r, &w);
        assert_eq!(f32_at(&r, FALLOFF_MAX), 125.0);
        assert_eq!(f32_at(&r, FALLOFF_EXPONENT), 8.0);
        assert_eq!((f32_at(&r, INNER_CONE), f32_at(&r, OUTER_CONE)), (30.0, 60.0));
        assert_eq!(f32_at(&r, LIGHTS_OFF + INTENSITY), 2.0);
        // The scaled record still validates, and a rescan writes nothing.
        assert_eq!(check_settings(&r), Ok(()));
        assert!(plan_record(&mut t, array, 0, &r, range).is_empty());
        assert_eq!(t.seen[&(array, 0, 0, Field::FalloffMax)], (50.0f32.to_bits(), 125.0f32.to_bits()));
        // A reload (the original back) is scaled from the original again.
        assert_eq!(plan_record(&mut t, array, 0, &record(3, 20, &[(0, 2.0, 4.0)]), range), w);
        // Both factors: the falloff first, then the light and its corona.
        let mut t2 = SideTable::default();
        let both = Factors { intensity: 2.25, range: 2.0 };
        let w = plan_record(&mut t2, array, 0, &record(3, 20, &[(0, 2.0, 4.0)]), both);
        assert_eq!(w, vec![(0, Field::FalloffMax, 100.0), (0, Field::Intensity, 4.5), (0, Field::Corona, 6.0)]);
        // Capped at FALLOFF_CAP, and never lowered: 400 x4 -> 1000; 2000 stays.
        let mut t3 = SideTable::default();
        let far = Factors { intensity: 1.0, range: MAX_RANGE };
        let mut big = record(4, 20, &[(0, 2.0, 4.0)]);
        put_f32(&mut big, FALLOFF_MAX, 400.0);
        let w = plan_record(&mut t3, array, 0, &big, far);
        assert_eq!(w, vec![(0, Field::FalloffMax, FALLOFF_CAP)]);
        apply_to(&mut big, &w);
        assert_eq!(check_settings(&big), Ok(()));
        assert!(plan_record(&mut t3, array, 0, &big, far).is_empty());
        put_f32(&mut big, FALLOFF_MAX, 2000.0);
        assert!(plan_record(&mut t3, array, 1, &big, far).is_empty());
        assert_eq!(f32_at(&big, FALLOFF_MAX), 2000.0);
        // The cap lies within what validation accepts.
        assert!(FALLOFF_CAP <= MAX_FALLOFF);
        // The field sits in the record, not in a light.
        assert_eq!(Field::FalloffMax.offset_in(7), FALLOFF_MAX);
        assert_eq!(Field::Intensity.offset_in(1), LIGHTS_OFF + LIGHT_SIZE + INTENSITY);
        assert_eq!(min_max([50.0, 125.0, 80.0]), "50.0..125.0");
        assert_eq!(min_max(std::iter::empty::<f32>()), "-");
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
    fn sirens_extend_and_snapshot_in_memory() {
        let recs: Vec<Vec<u8>> = (1..=6u8).map(|i| record(i, 20, &[(0, 2.0, 1.0)])).collect();
        let mut words = vec![0u64; (8 * SETTINGS_SIZE) / 8];
        let bytes = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), 8 * SETTINGS_SIZE) };
        for (i, r) in recs.iter().enumerate() {
            bytes[(i + 1) * SETTINGS_SIZE..(i + 2) * SETTINGS_SIZE].copy_from_slice(r);
        }
        let first = words.as_ptr() as usize + SETTINGS_SIZE;
        let mut rec = [0u8; SETTINGS_SIZE];
        // Found as records 2 and 3: grows to all six (zeros on either side end it).
        assert_eq!(extend(first + 2 * SETTINGS_SIZE, 2, SETTINGS_SIZE, &mut rec), (first, 6));
        let mut snap = vec![0u8; 3 * SETTINGS_SIZE];
        assert!(snapshot(first, 2 * SETTINGS_SIZE, 3, &mut snap));
        assert_eq!((snap[0], snap[SETTINGS_SIZE], snap[2 * SETTINGS_SIZE]), (1, 3, 5));
        // The zeros after the last record do not validate.
        assert!(!snapshot(first + 5 * SETTINGS_SIZE, SETTINGS_SIZE, 2, &mut snap));
    }
}
