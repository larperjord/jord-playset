//! Diagnostics for the area-name popup (build 1.0.2.1, `LARP_AREA_LOG=1`):
//! logs each new text a HUD element shows (the small area name above the
//! minimap is one) and each picture the UI fetches or gives to an element (the
//! big popup of a first visit is one), with the callers found up the stack.
//! Comparing a first visit with a revisit shows what puts the popup up.
//!
//! Off unless `LARP_AREA_LOG=1`. Only reads. A picture is logged again once it
//! hasn't been asked for in 10 seconds; [`poll`] says each minute what the
//! logging cost.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use larp_loader::callhook::{self, Regs};

/// The image this is for (`blake3_hex` starts with it): 1.0.2.1.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

const ELEMENT_TEXT: usize = 0;
const TEXTURE_FETCH: usize = 1;
const IMAGE_SET: usize = 2;

/// Offset, prologue (whole instructions, checked before the hook is written),
/// name, routine.
const HOOKS: [(usize, &[u8], &str, callhook::Before); 3] = [
    // `UI_SetMemberString(element, const char* member, const char* text, bool force)`.
    (0x010d_b4c0, &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x70], "element text", element_text),
    // `GetTexture(out, u64 dictionary key, u32 texture hash, bool*, bool*)`.
    (0x0076_c770, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28], "texture fetch", texture_fetch),
    // A data-bound image element gets a texture: `(element, ?, u64 dictionary key, u32 texture hash, u64, bool)`.
    (0x022c_abb0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53], "image set", image_set),
];

const MAX_LINES: usize = 20_000;
const MAX_TEXT: usize = 96;
/// Entries kept in each of the two maps below before they start over.
const MAX_KEPT: usize = 16_384;
const AGAIN_SECS: u64 = 10;
const REPORT_SECS: u64 = 60;

static ON: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static LINES: AtomicUsize = AtomicUsize::new(0);
static LAST_TEXT: Mutex<Option<HashMap<u32, u64>>> = Mutex::new(None);
static PICTURES: Mutex<Option<HashMap<u64, Instant>>> = Mutex::new(None);
static REPORTED: Mutex<Option<Instant>> = Mutex::new(None);
static CALLS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static NANOS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// How many bytes from `at` (up to `want`) are committed, readable memory.
pub(crate) fn readable_len(at: u64, want: usize) -> usize {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    if !(0x1_0000..=0x7fff_ffff_ffff).contains(&at) {
        return 0;
    }
    // SAFETY: plain data, filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a query of our own address space.
    let got = unsafe { VirtualQuery(at as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
    if got == 0 || info.State != MEM_COMMIT || info.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0 || info.Protect == 0 {
        return 0;
    }
    let end = info.BaseAddress as u64 + info.RegionSize as u64;
    (end.saturating_sub(at) as usize).min(want)
}

fn readable(at: u64, len: usize) -> bool {
    readable_len(at, len) == len
}

/// Return addresses into the image found on the stack above the entry (a call
/// just before each), as image offsets: roughly the chain of callers (stale
/// slots may show up too).
fn stack_callers(regs: *mut Regs) -> String {
    let base = BASE.load(Ordering::Relaxed) as u64;
    // SAFETY: the thunk's saved registers; only the field's address is taken.
    let start = unsafe { std::ptr::addr_of!((*regs).ret) } as u64 + 8;
    let len = readable_len(start, 0x600) & !7;
    let mut found = Vec::new();
    for i in 0..len / 8 {
        // SAFETY: readable just now.
        let v = unsafe { ((start + i as u64 * 8) as *const u64).read_unaligned() };
        let off = v.wrapping_sub(base);
        if !(0x1000..0x0700_0000).contains(&off) || !readable(v - 6, 6) {
            continue;
        }
        // SAFETY: readable above.
        let b: [u8; 6] = unsafe { ((v - 6) as *const [u8; 6]).read_unaligned() };
        if b[1] == 0xe8 || (b[4] == 0xff && b[5] & 0x38 == 0x10) || (b[0] == 0xff && b[1] & 0x38 == 0x10) {
            found.push(format!("{off:#x}"));
            if found.len() == 10 {
                break;
            }
        }
    }
    found.join(" ")
}

fn hash(parts: &[u64]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// Room for one more line.
fn room() -> bool {
    let n = LINES.fetch_add(1, Ordering::Relaxed);
    if n == MAX_LINES {
        tracing::info!("area log: {MAX_LINES} lines, no more this run");
    }
    n < MAX_LINES
}

/// Whether `key` wasn't asked for in the last [`AGAIN_SECS`].
fn again(key: u64, now: Instant) -> bool {
    let mut at = PICTURES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = at.get_or_insert_with(HashMap::new);
    if at.len() >= MAX_KEPT {
        at.retain(|_, t| now.duration_since(*t).as_secs() < AGAIN_SECS);
    }
    at.insert(key, now).is_none_or(|t| now.duration_since(t).as_secs() >= AGAIN_SECS)
}

/// The C string at `at`, up to `max` bytes; `None` for a null pointer.
///
/// # Safety
/// `at` is null or a NUL-terminated string.
unsafe fn c_bytes<'a>(at: u64, max: usize) -> Option<&'a [u8]> {
    if at < 0x1_0000 {
        return None;
    }
    let p = at as *const u8;
    let mut n = 0;
    // SAFETY: nothing past the terminator is read.
    while n < max && unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    // SAFETY: just read.
    Some(unsafe { std::slice::from_raw_parts(p, n) })
}

/// A text worth a line: not empty, and not a counter (distance, time, money).
fn worth_saying(text: &[u8]) -> bool {
    text.trim_ascii_start().first().is_some_and(|c| !c.is_ascii_digit() && !b"+-$".contains(c))
}

/// A UI element handle's id: `*(u32*)(*(u64*)(handle + 8) + 0x14)`.
fn element_id(handle: u64) -> u32 {
    if !readable(handle.wrapping_add(8), 8) {
        return 0;
    }
    // SAFETY: readable above.
    let inner = unsafe { ((handle + 8) as *const u64).read_unaligned() };
    if !readable(inner.wrapping_add(0x14), 4) {
        return 0;
    }
    // SAFETY: readable above.
    unsafe { ((inner + 0x14) as *const u32).read_unaligned() }
}

fn spent(which: usize, since: Instant) {
    CALLS[which].fetch_add(1, Ordering::Relaxed);
    NANOS[which].fetch_add(since.elapsed().as_nanos() as u64, Ordering::Relaxed);
}

fn caller(r: &Regs) -> u64 {
    r.ret.wrapping_sub(BASE.load(Ordering::Relaxed) as u64)
}

unsafe extern "C" fn element_text(regs: *mut Regs) {
    let start = Instant::now();
    // SAFETY: the thunk's saved registers.
    let r = unsafe { *regs };
    // SAFETY: the function's own two string arguments, which it reads too.
    let (member, text) = unsafe { (c_bytes(r.rdx, 16), c_bytes(r.r8, MAX_TEXT)) };
    if let (Some(b"text" | b"htmltext"), Some(text)) = (member, text)
        && worth_saying(text)
    {
        let id = element_id(r.rcx);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        let shown = h.finish();
        let new = {
            let mut last = LAST_TEXT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let last = last.get_or_insert_with(HashMap::new);
            if last.len() >= MAX_KEPT {
                last.clear();
            }
            last.insert(id, shown) != Some(shown)
        };
        if new && room() {
            tracing::info!(
                element = format_args!("{id:#x}"),
                text = %String::from_utf8_lossy(text),
                caller = format_args!("{:#x}", caller(&r)),
                stack = %stack_callers(regs),
                "area log: text"
            );
        }
    }
    spent(ELEMENT_TEXT, start);
}

unsafe extern "C" fn texture_fetch(regs: *mut Regs) {
    let start = Instant::now();
    // SAFETY: the thunk's saved registers.
    let r = unsafe { *regs };
    let (key, texture, caller) = (r.rdx, r.r8 as u32, caller(&r));
    if again(hash(&[1, key, u64::from(texture), caller]), start) && room() {
        tracing::info!(
            dictionary = format_args!("{key:#x}"),
            texture = format_args!("{texture:#010x}"),
            caller = format_args!("{caller:#x}"),
            stack = %stack_callers(regs),
            "area log: texture fetch"
        );
    }
    spent(TEXTURE_FETCH, start);
}

unsafe extern "C" fn image_set(regs: *mut Regs) {
    let start = Instant::now();
    // SAFETY: the thunk's saved registers.
    let r = unsafe { *regs };
    let (key, texture) = (r.r8, r.r9 as u32);
    if again(hash(&[2, r.rcx, key, u64::from(texture)]), start) && room() {
        tracing::info!(
            element = format_args!("{:#x}", r.rcx),
            dictionary = format_args!("{key:#x}"),
            texture = format_args!("{texture:#010x}"),
            caller = format_args!("{:#x}", caller(&r)),
            stack = %stack_callers(regs),
            "area log: image set"
        );
    }
    spent(IMAGE_SET, start);
}

/// Called from the pad poll: each minute, how often the hooks ran and what
/// they cost. One atomic load while off.
pub fn poll() {
    if !ON.load(Ordering::Acquire) {
        return;
    }
    let now = Instant::now();
    let Ok(mut last) = REPORTED.try_lock() else { return };
    if now.duration_since(*last.get_or_insert(now)).as_secs() < REPORT_SECS {
        return;
    }
    *last = Some(now);
    let took = |i: usize| (CALLS[i].swap(0, Ordering::Relaxed), NANOS[i].swap(0, Ordering::Relaxed) as f64 / 1e6);
    let (text, fetch, set) = (took(ELEMENT_TEXT), took(TEXTURE_FETCH), took(IMAGE_SET));
    tracing::info!(
        "area log: last minute: texts {} calls {:.1} ms, fetches {} calls {:.1} ms, images {} calls {:.1} ms",
        text.0, text.1, fetch.0, fetch.1, set.0, set.1
    );
}

/// Hooks the functions when `LARP_AREA_LOG=1` and the image is build 1.0.2.1.
/// Call before the title runs.
pub fn install_for(blake3_hex: &str, base: usize) {
    if !std::env::var("LARP_AREA_LOG").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!("area log: not for this game version");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    let mut hooked = 0;
    for (offset, prologue, name, routine) in HOOKS {
        // SAFETY: the mapped image of this build before the title runs;
        // `hook_entry` compares the prologue first.
        match unsafe { callhook::hook_entry(base + offset, prologue, routine) } {
            Ok(()) => hooked += 1,
            Err(e) => tracing::warn!(function = name, error = %e, "area log: not hooked"),
        }
    }
    ON.store(hooked > 0, Ordering::Release);
    tracing::info!(hooked, of = HOOKS.len(), "area log: on (LARP_AREA_LOG=1)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areadiag_texts_leave_out_counters() {
        assert!(worth_saying(b"Washington Beach"));
        assert!(worth_saying("Église".as_bytes()));
        for no in [&b""[..], b"  ", b"12 m", b" 3:41", b"$250", b"-5", b"+10"] {
            assert!(!worth_saying(no));
        }
    }

    #[test]
    fn areadiag_strings_stop_at_the_end() {
        // SAFETY: terminated strings of ours, or null.
        unsafe {
            assert_eq!(c_bytes(c"text".as_ptr() as u64, 16), Some(&b"text"[..]));
            assert_eq!(c_bytes(c"a longer one".as_ptr() as u64, 3), Some(&b"a l"[..]));
            assert_eq!(c_bytes(0, 16), None);
        }
    }

    #[test]
    fn areadiag_says_a_picture_again_after_a_while() {
        let t = Instant::now();
        let after = |s| t + std::time::Duration::from_secs(s);
        let key = hash(&[9, 9, 9]);
        assert!(again(key, t));
        assert!(!again(key, after(5)));
        assert!(!again(key, after(14)), "asked for all along");
        assert!(again(key, after(24)));
    }

    #[test]
    fn areadiag_reads_only_readable_memory() {
        let v = [1u8; 64];
        assert_eq!(readable_len(v.as_ptr() as u64, 64), 64);
        assert_eq!(readable_len(0, 8), 0);
        assert_eq!(element_id(0), 0);
    }
}
