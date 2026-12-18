//! The colour of a presented frame without the title's interface, for
//! FSR frame generation's UI exclusion (FSR's `hudless`): the layer's own
//! FSR generation ([`crate::dlssfg`]) and AMD's frame-generation swap chain
//! ([`crate::fsrfg::Proxy`]). Ported from LarpCity v1.3.1 (SophieTheDoe's
//! interface-composite capture, gamingwithhomie's `LARP_FG_HUDLESS=0`, and
//! the graded-picture path for game build 1.0.2.1), itself after
//! `victory-gpu`'s `streamline.rs` hudless capture.
//!
//! Two ways the frame without the interface is found, both from
//! `crate::draw` while FSR frame generation runs ([`wanted`]):
//!
//! - The title's interface composite ([`INTERFACE_COMPOSITE`]: one triangle,
//!   one instance, both shader hashes) draws into a texture the title presents
//!   ([`SHOWN`]): the texture as it is before that draw is copied into one of
//!   our textures in front of it ([`before_target_draw`]).
//! - The title's last pass grades one full-size picture into the texture it
//!   presents with no blending ([`FINAL`], [`GRADED`]), and the interface is
//!   drawn into that picture first: the picture is copied in front of the
//!   first blended draw into it after its last opaque one ([`graded_draw`]),
//!   and after the title's last pass the same draw (the title's own pipeline,
//!   nothing made anew) runs again into a texture of ours with the copy
//!   swapped into the picture, put back after ([`regrade_begin`],
//!   [`regrade_end`]).
//!
//! One copy a list ([`crate::host::HostList::hudless`]); a list that recorded
//! one has it taken at its submission ([`submitted`], from `crate::host`), and
//! the present of its target ([`presented`], from `crate::host`) takes the
//! first copy submitted for it since the target's last present.
//!
//! Our textures rest in the state of a copy's destination; a consumer moves
//! one to its read and back on its own list, and holds the copy's lease
//! ([`Hudless`]) until that list has run, so no later copy is written into it
//! meanwhile. Only copies, barriers and that one repeated draw are recorded:
//! no shader or pipeline is made for any of it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_FLAG_NONE,
    D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET,
    ID3D12Resource,
};
use windows::core::Interface;

use crate::host::HostList;
use crate::object::This;
use crate::pipeline::host::HostPipeline;

/// The title's interface composite where the interface is no plane of the
/// present: one triangle that blends the interface target over the
/// frame's colour, the frame's last draw into the texture it presents.
/// The hashes are the shaders' content hashes (`pipeline.rs` `Shader::hash`,
/// blake3's first 16 hex digits), as `victory-gpu` names the same draw.
pub(crate) const INTERFACE_COMPOSITE: [&str; 2] = ["0602c2384acbb3b2", "a78d088fa55aa495"];

/// `LARP_FG_HUDLESS=0` (`off`, `false`, `no`): the capture is off, and frame
/// generation works exactly as it did before it existed.
fn switched_off() -> bool {
    static OFF: OnceLock<bool> = OnceLock::new();
    *OFF.get_or_init(|| {
        let off = std::env::var("LARP_FG_HUDLESS").is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no"));
        if off {
            tracing::info!("hudless: LARP_FG_HUDLESS=0, interface capture off");
        }
        off
    })
}

/// Whether FSR frame generation that takes the colour without the interface
/// ran at the last present ([`presented`]).
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether draws are looked at for the colour without the interface: FSR
/// frame generation runs, and the capture is not switched off.
#[inline]
pub(crate) fn wanted() -> bool {
    ACTIVE.load(Ordering::Relaxed) && !switched_off()
}

/// The host textures of the last presents (their addresses): the textures
/// the title presents (it has two, in turn).
static SHOWN: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static SHOWN_NEXT: AtomicU32 = AtomicU32::new(0);

/// A copy of a presented texture taken in front of the interface composite.
struct Copied {
    id: u64,
    /// The host texture copied (its address).
    target: usize,
    texture: ID3D12Resource,
}

/// The copies recorded in lists not submitted yet, and those submitted and
/// not presented yet, in submission order.
static HUD_PENDING: Mutex<Vec<Copied>> = Mutex::new(Vec::new());
static HUD_SUBMITTED: Mutex<Vec<Copied>> = Mutex::new(Vec::new());
static HUD_NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Textures in the ring the copies go into (a present reads one while later
/// lists may already be recorded).
const HUD_RING: usize = 6;

struct HudlessTextures {
    size: [u32; 2],
    format: i32,
    textures: [ID3D12Resource; HUD_RING],
    /// Each texture's lease ([`Hudless`]): alive while a list of frame
    /// generation's that reads the texture may not have run yet; not written
    /// over then.
    leases: [Weak<()>; HUD_RING],
}

static HUD_TEXTURES: Mutex<Option<HudlessTextures>> = Mutex::new(None);

/// The frame's colour without the interface, in the state of a copy's
/// destination, and the lease that keeps a later copy out of it: held
/// (cloned) with what the list that reads it keeps, until it has run.
#[derive(Clone)]
pub(crate) struct Hudless {
    pub(crate) texture: ID3D12Resource,
    _lease: Arc<()>,
}

/// A lease on `texture`, one of the ring's.
fn lease(texture: &ID3D12Resource) -> Option<Arc<()>> {
    let mut slot = lock(&HUD_TEXTURES);
    let ring = slot.as_mut()?;
    let at = ring.textures.iter().position(|t| t.as_raw() == texture.as_raw())?;
    let lease = ring.leases[at].upgrade().unwrap_or_else(|| Arc::new(()));
    ring.leases[at] = Arc::downgrade(&lease);
    Some(lease)
}

// Since the last line about it (every ten seconds): copies recorded,
// presents tagged with one, presents with frame generation on that had
// none, composite draws, those after a copy in their list, draws of other
// pipelines into a presented texture, copies with no free texture.
static HUD_COUNTS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
const HUD_COPIES: usize = 0;
const HUD_TAGGED: usize = 1;
const HUD_MISSING: usize = 2;
const HUD_COMPOSITES: usize = 3;
const HUD_AGAIN: usize = 4;
const HUD_OTHERS: usize = 5;
const HUD_BUSY: usize = 6;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the card's time in the copies recorded here goes under
/// (`crate::cardzones`): the draw behind it takes a mark of its own.
pub(crate) const CARD_COPY: &str = "layer: frame generation's copy of the colour without the interface";

/// The layout of the whole of `copy` (one subresource) at this point of
/// `list`'s recording; `None` for a texture of more than one.
fn layout_now(list: &HostList, copy: &Arc<crate::resource::HostTexture>) -> Option<u32> {
    if copy.shape() != [1, 1, 1] {
        return None;
    }
    list.layout_of_now(copy, 0)
}

/// Before a draw of `pipeline` into `target` alone (no depth), with frame
/// generation: if `target` is a texture the title presents ([`SHOWN`]) and
/// the draw is the title's interface composite ([`INTERFACE_COMPOSITE`];
/// `triangle`: one triangle, one instance), the target as it is now, the
/// frame without the interface, is copied into a texture of ours, recorded
/// into `list` in front of the draw; the present after the list's submission
/// takes it. One copy a list. A draw into the picture the title's last pass
/// grades goes to [`graded_draw`]. Other pipelines that draw into a
/// presented texture are named in the log once each with their shader
/// hashes. `reads`: what the draw reads, for those lines (diagnostics
/// builds); `input`: the one full-size texture the draw's pixel stage reads.
pub(crate) fn before_target_draw(
    list: &HostList,
    target: This,
    pipeline: &HostPipeline,
    triangle: bool,
    reads: &dyn Fn() -> Vec<String>,
    input: &dyn Fn([u32; 2]) -> Option<This>,
) {
    let Some(texture) = crate::resource::host_resource(target) else {
        return;
    };
    if target as usize == GRADED.load(Ordering::Relaxed) {
        graded_draw(list, target, texture, pipeline, triangle, reads);
        return;
    }
    let shown = texture.as_raw() as usize;
    if !SHOWN.iter().any(|s| s.load(Ordering::Relaxed) == shown) {
        return;
    }
    let key = std::ptr::from_ref(pipeline) as usize;
    if triangle && !blends(pipeline) {
        let final_key = FINAL.load(Ordering::Relaxed);
        if final_key == 0 || final_key == key {
            // SAFETY: a live texture.
            let desc = unsafe { texture.GetDesc() };
            if let Some(graded) = input([desc.Width as u32, desc.Height]) {
                FINAL.store(key, Ordering::Relaxed);
                if GRADED.swap(graded as usize, Ordering::Relaxed) != graded as usize {
                    tracing::info!(
                        pipeline = %pipeline.name,
                        "frame generation: the title's last pass grades one full-size picture into the \
                         texture it presents; the interface is drawn into that picture first, so the colour \
                         without the interface is graded from a copy of it taken before the interface"
                    );
                }
            }
        }
    }
    // Lock-free caches for the handful of pipelines that ever draw into a
    // presented texture: no lock or shader hash scan on every such draw.
    static COMPOSITE_SEEN: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
    static COMPOSITE_LEN: AtomicU32 = AtomicU32::new(0);
    static SEEN: [AtomicUsize; 24] = [const { AtomicUsize::new(0) }; 24];
    static SEEN_LEN: AtomicU32 = AtomicU32::new(0);
    static SEEN_LOCK: Mutex<()> = Mutex::new(());

    let composite = if !triangle {
        false
    } else {
        let cn = (COMPOSITE_LEN.load(Ordering::Acquire) as usize).min(COMPOSITE_SEEN.len());
        if COMPOSITE_SEEN[..cn].iter().any(|s| s.load(Ordering::Relaxed) == key) {
            true
        } else {
            let sn = (SEEN_LEN.load(Ordering::Acquire) as usize).min(SEEN.len());
            if SEEN[..sn].iter().any(|s| s.load(Ordering::Relaxed) == key) {
                false
            } else {
                let matched =
                    INTERFACE_COMPOSITE.iter().all(|hash| pipeline.stages.iter().any(|s| s.shader.hash == *hash));
                if matched {
                    let _guard = lock(&SEEN_LOCK);
                    let cn = (COMPOSITE_LEN.load(Ordering::Relaxed) as usize).min(COMPOSITE_SEEN.len());
                    if cn < COMPOSITE_SEEN.len() && !COMPOSITE_SEEN[..cn].iter().any(|s| s.load(Ordering::Relaxed) == key)
                    {
                        COMPOSITE_SEEN[cn].store(key, Ordering::Relaxed);
                        COMPOSITE_LEN.store((cn + 1) as u32, Ordering::Release);
                    }
                }
                matched
            }
        }
    };
    if !composite {
        HUD_COUNTS[HUD_OTHERS].fetch_add(1, Ordering::Relaxed);
        let sn = (SEEN_LEN.load(Ordering::Acquire) as usize).min(SEEN.len());
        if sn < SEEN.len() && !SEEN[..sn].iter().any(|s| s.load(Ordering::Relaxed) == key) {
            let _guard = lock(&SEEN_LOCK);
            let sn = (SEEN_LEN.load(Ordering::Relaxed) as usize).min(SEEN.len());
            if sn < SEEN.len() && !SEEN[..sn].iter().any(|s| s.load(Ordering::Relaxed) == key) {
                SEEN[sn].store(key, Ordering::Relaxed);
                SEEN_LEN.store((sn + 1) as u32, Ordering::Release);
                let hashes: Vec<&str> = pipeline.stages.iter().map(|s| s.shader.hash.as_str()).collect();
                tracing::info!(
                    pipeline = %pipeline.name,
                    state = %pipeline.state,
                    triangle,
                    hashes = ?hashes,
                    after_the_copy_in_its_list = list.hudless() != 0,
                    reads = ?reads(),
                    "frame generation: this pipeline draws into the texture the title presents (the scene's \
                     composite does; an interface drawn here before the interface composite would be in the \
                     colour without the interface)"
                );
            }
        }
        return;
    }
    HUD_COUNTS[HUD_COMPOSITES].fetch_add(1, Ordering::Relaxed);
    if list.hudless() != 0 {
        HUD_COUNTS[HUD_AGAIN].fetch_add(1, Ordering::Relaxed);
        return;
    }
    let id = HUD_NEXT_ID.fetch_add(1, Ordering::Relaxed) + 1;
    // The target's host copy and the layout it is in at this point of the
    // list's recording: the copy's barriers bracket from and back to it.
    let Some(host_texture) = crate::resource::host_copy(target) else { return };
    let Some(layout) = layout_now(list, &host_texture) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "frame generation: the presented texture has more than one subresource; no colour without \
                 the interface is copied for it (said once)"
            );
        }
        return;
    };
    let Some(copy) = hudless_texture(texture, id) else { return };
    // The barriers the list has queued run first: the layout above has them.
    list.note_gpu_work();
    crate::cardzones::own(list, CARD_COPY);
    // To a layout that holds the copy's read, the copy, back to the layout
    // the draw's own preparation finds it in.
    let [to, back] = crate::barriers::around(texture, crate::barriers::WHOLE, layout, crate::barriers::ACCESS_COPY_SOURCE);
    crate::barriers::record_textures(&list.list, std::slice::from_ref(&to));
    // SAFETY: an open list; the source is in a copy-source layout in it,
    // ours is a copy's destination; same size, one level, formats of one
    // family.
    unsafe { list.list.CopyResource(&copy, texture) };
    crate::barriers::record_textures(&list.list, std::slice::from_ref(&back));
    list.keep(&copy);
    // The host copy outlives the title's release of its resource until the
    // list has run.
    list.hold(Box::new(host_texture));
    let mut pending = lock(&HUD_PENDING);
    pending.retain(|c| id.saturating_sub(c.id) < 16);
    pending.push(Copied { id, target: shown, texture: copy });
    drop(pending);
    list.mark_hudless(id);
    HUD_COUNTS[HUD_COPIES].fetch_add(1, Ordering::Relaxed);
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !ONCE.swap(true, Ordering::Relaxed) {
        // SAFETY: a live texture.
        let desc = unsafe { texture.GetDesc() };
        tracing::info!(
            width = desc.Width,
            height = desc.Height,
            format = desc.Format.0,
            pipeline = %pipeline.name,
            state = %pipeline.state,
            "frame generation: the colour without the interface is copied in front of the title's \
             interface composite (first time)"
        );
    }
}

/// One of the ring's textures the colour without the interface is copied to
/// (the first of them, from `id` on, that no pending or submitted copy names
/// and no lease holds), made like `target` in the swap chain's format;
/// `None` if `target` is no plain 2D texture of a format that is shown, or
/// all are in use.
fn hudless_texture(target: &ID3D12Resource, id: u64) -> Option<ID3D12Resource> {
    // SAFETY: a live texture.
    let desc = unsafe { target.GetDesc() };
    let plain = desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.DepthOrArraySize == 1
        && desc.MipLevels == 1
        && desc.SampleDesc.Count == 1;
    let format = crate::host::swap_format(desc.Format).filter(|_| plain);
    let Some(format) = format else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                format = desc.Format.0,
                levels = desc.MipLevels,
                samples = desc.SampleDesc.Count,
                "frame generation: the presented texture cannot be copied for the colour without the \
                 interface; none is given (said once)"
            );
        }
        return None;
    };
    let size = [desc.Width as u32, desc.Height];
    let mut slot = lock(&HUD_TEXTURES);
    if slot.as_ref().is_none_or(|t| t.size != size || t.format != format.0) {
        let mut ours = desc;
        ours.Format = format;
        // (A render target too: the colour without the interface may be graded into it, `regrade_begin`.)
        ours.Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        ours.Alignment = 0;
        // Textures a lease still holds stay alive in the lists that keep them.
        let textures = (0..HUD_RING)
            .map(|_| crate::dlssfg::texture(&ours, D3D12_RESOURCE_STATE_COPY_DEST))
            .collect::<Option<Vec<_>>>()?;
        let textures: [ID3D12Resource; HUD_RING] = textures.try_into().ok()?;
        *slot = Some(HudlessTextures { size, format: format.0, textures, leases: std::array::from_fn(|_| Weak::new()) });
    }
    let ring = slot.as_ref()?;
    let textures = &ring.textures;
    // A texture a copy still to be presented names is not written over.
    let pending = lock(&HUD_PENDING);
    let submitted = lock(&HUD_SUBMITTED);
    let busy = |t: &ID3D12Resource| {
        let at = t.as_raw() as usize;
        pending.iter().chain(submitted.iter()).any(|c| c.texture.as_raw() as usize == at)
    };
    let leased = |i: usize| ring.leases[i].strong_count() > 0;
    for i in 0..HUD_RING {
        let pick = (id as usize + i) % HUD_RING;
        if !busy(&textures[pick]) && !leased(pick) {
            return Some(textures[pick].clone());
        }
    }
    drop((pending, submitted));
    HUD_COUNTS[HUD_BUSY].fetch_add(1, Ordering::Relaxed);
    None
}

/// A host list that recorded copy `id` of the colour without the interface
/// is submitted (in submission order, before the present that follows it).
pub(crate) fn submitted(id: u64) {
    if id == 0 {
        return;
    }
    let copied = {
        let mut pending = lock(&HUD_PENDING);
        let at = pending.iter().position(|c| c.id == id);
        at.map(|i| pending.swap_remove(i))
    };
    if let Some(copied) = copied {
        let mut submitted = lock(&HUD_SUBMITTED);
        if submitted.len() >= 8 {
            submitted.remove(0);
        }
        submitted.push(copied);
    }
}

/// At a present of host texture `shown` (the title's own, before anything
/// of the layer's stands in for it): it is one the title presents
/// ([`SHOWN`]), and the first copy of it submitted since its last present,
/// if any, is the frame's colour without the interface, leased. Called for
/// every present, frame generation or not: a copy is never left for a later
/// frame's present to take. `active`: FSR frame generation that takes the
/// colour runs now ([`wanted`] from here on).
pub(crate) fn presented(shown: &ID3D12Resource, active: bool) -> Option<Hudless> {
    ACTIVE.store(active, Ordering::Relaxed);
    let shown_addr = shown.as_raw() as usize;
    if !SHOWN.iter().any(|s| s.load(Ordering::Relaxed) == shown_addr) {
        SHOWN[SHOWN_NEXT.fetch_add(1, Ordering::Relaxed) as usize % SHOWN.len()].store(shown_addr, Ordering::Relaxed);
    }
    let mut submitted = lock(&HUD_SUBMITTED);
    let first = submitted.iter().position(|c| c.target == shown_addr).map(|i| submitted.remove(i));
    submitted.retain(|c| c.target != shown_addr);
    drop(submitted);
    if first.is_some() {
        HUD_COUNTS[HUD_TAGGED].fetch_add(1, Ordering::Relaxed);
    } else if wanted() {
        HUD_COUNTS[HUD_MISSING].fetch_add(1, Ordering::Relaxed);
    }
    // Every ten seconds while it runs: where the copies stand.
    if wanted() {
        static REPORT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
        let mut report = lock(&REPORT);
        let now = std::time::Instant::now();
        if report.is_none_or(|last| now.duration_since(last) >= std::time::Duration::from_secs(10)) {
            *report = Some(now);
            drop(report);
            let take = |n: usize| HUD_COUNTS[n].swap(0, Ordering::Relaxed);
            tracing::debug!(
                copies = take(HUD_COPIES),
                tagged = take(HUD_TAGGED),
                missing = take(HUD_MISSING),
                composites = take(HUD_COMPOSITES),
                again = take(HUD_AGAIN),
                others = take(HUD_OTHERS),
                busy = take(HUD_BUSY),
                "frame generation: hudless copies, last ten seconds"
            );
        }
    }
    let texture = first?.texture;
    let lease = lease(&texture)?;
    Some(Hudless { texture, _lease: lease })
}

// The title's last pass ([`FINAL`]: its host pipeline's address) grades one
// full-size picture ([`GRADED`]: the title's texture) into the texture it
// presents, with no blending; the interface is drawn into that picture before
// (build 1.0.2.1, any upscaler of ours). So the colour without the interface
// is a copy of the picture taken in front of the first blended draw into it
// after its last opaque one ([`graded_draw`]), graded into a texture of ours
// by the same pass again after the title's own ([`regrade_begin`],
// [`regrade_end`]: the picture's content swapped for the copy around it).
static FINAL: AtomicUsize = AtomicUsize::new(0);
static GRADED: AtomicUsize = AtomicUsize::new(0);

/// Whether the pipeline blends into its first target.
fn blends(pipeline: &HostPipeline) -> bool {
    pipeline.state.contains("blend true")
}

/// Where the picture stands in the frame being drawn ([`crate::queue::presented`]'s count).
struct GradedFrame {
    /// The frame whose opaque draw into the picture came last.
    scene: u64,
    /// The frame a copy was taken in.
    copied: u64,
    /// The copy of this frame, with the title's texture it is of.
    copy: Option<(u64, usize, ID3D12Resource)>,
}

static GRADED_FRAME: Mutex<GradedFrame> = Mutex::new(GradedFrame { scene: u64::MAX, copied: u64::MAX, copy: None });

/// Textures of ours the size and format of the picture: copies of it without
/// the interface, and copies of it as the title left it, in turn.
const GRADED_RING: usize = 3;
static GRADED_TEXTURES: Mutex<Option<([u32; 2], i32, Vec<ID3D12Resource>)>> = Mutex::new(None);
static GRADED_NEXT: AtomicUsize = AtomicUsize::new(0);

fn graded_texture(like: &ID3D12Resource, which: usize) -> Option<ID3D12Resource> {
    // SAFETY: a live texture.
    let desc = unsafe { like.GetDesc() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.MipLevels != 1 || desc.DepthOrArraySize != 1 {
        return None;
    }
    let size = [desc.Width as u32, desc.Height];
    let mut slot = lock(&GRADED_TEXTURES);
    if slot.as_ref().is_none_or(|(s, f, _)| *s != size || *f != desc.Format.0) {
        let mut ours = desc;
        ours.Flags = D3D12_RESOURCE_FLAG_NONE;
        ours.Alignment = 0;
        let made = (0..GRADED_RING * 2)
            .map(|_| crate::dlssfg::texture(&ours, D3D12_RESOURCE_STATE_COPY_DEST))
            .collect::<Option<Vec<_>>>()?;
        *slot = Some((size, desc.Format.0, made));
    }
    slot.as_ref().map(|(_, _, t)| t[which % t.len()].clone())
}

/// A draw into the picture the title's last pass grades: its last opaque
/// full-size draw of a frame is the scene; in front of the first blended draw
/// after it (the interface's first), the picture is copied.
fn graded_draw(
    list: &HostList,
    target: This,
    texture: &ID3D12Resource,
    pipeline: &HostPipeline,
    triangle: bool,
    reads: &dyn Fn() -> Vec<String>,
) {
    let key = std::ptr::from_ref(pipeline) as usize;
    let blended = blends(pipeline);
    static SEEN: [AtomicUsize; 24] = [const { AtomicUsize::new(0) }; 24];
    static SEEN_LEN: AtomicU32 = AtomicU32::new(0);
    let n = (SEEN_LEN.load(Ordering::Acquire) as usize).min(SEEN.len());
    if n < SEEN.len() && !SEEN[..n].iter().any(|s| s.load(Ordering::Relaxed) == key) {
        SEEN[n].store(key, Ordering::Relaxed);
        SEEN_LEN.store((n + 1) as u32, Ordering::Release);
        let hashes: Vec<&str> = pipeline.stages.iter().map(|s| s.shader.hash.as_str()).collect();
        tracing::info!(
            pipeline = %pipeline.name,
            hashes = ?hashes,
            blended,
            triangle,
            reads = ?reads(),
            "frame generation: this pipeline draws into the picture the title's last pass grades"
        );
    }
    let frame = crate::queue::presented();
    let mut state = lock(&GRADED_FRAME);
    if !blended {
        if triangle {
            state.scene = frame;
        }
        return;
    }
    if state.scene != frame || state.copied == frame {
        return;
    }
    state.copied = frame;
    drop(state);
    let Some(host_texture) = crate::resource::host_copy(target) else { return };
    let Some(layout) = layout_now(list, &host_texture) else { return };
    let at = GRADED_NEXT.fetch_add(1, Ordering::Relaxed) % GRADED_RING;
    let Some(copy) = graded_texture(texture, at) else { return };
    // The barriers the list has queued run first: the layout above has them.
    list.note_gpu_work();
    crate::cardzones::own(list, CARD_COPY);
    let [to, back] = crate::barriers::around(texture, crate::barriers::WHOLE, layout, crate::barriers::ACCESS_COPY_SOURCE);
    crate::barriers::record_textures(&list.list, std::slice::from_ref(&to));
    // SAFETY: an open list; the source is in a copy-source layout in it, ours
    // is a copy's destination of its size and format.
    unsafe { list.list.CopyResource(&copy, texture) };
    crate::barriers::record_textures(&list.list, std::slice::from_ref(&back));
    list.keep(&copy);
    list.hold(Box::new(host_texture));
    lock(&GRADED_FRAME).copy = Some((frame, target as usize, copy));
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !ONCE.swap(true, Ordering::Relaxed) {
        tracing::info!(
            pipeline = %pipeline.name,
            "frame generation: the graded picture is copied in front of the interface's first draw (first time)"
        );
    }
}

/// Whether `pipeline` is the title's last pass ([`FINAL`]).
pub(crate) fn is_final(pipeline: &HostPipeline) -> bool {
    FINAL.load(Ordering::Relaxed) == std::ptr::from_ref(pipeline) as usize
}

/// What [`regrade_begin`] set up for [`regrade_end`].
pub(crate) struct Regrade {
    pub(crate) out: ID3D12Resource,
    id: u64,
    shown: usize,
    picture: ID3D12Resource,
    host_picture: Arc<crate::resource::HostTexture>,
    layout: u32,
    kept: ID3D12Resource,
    without: ID3D12Resource,
}

/// After the title's last pass drew into presented texture `shown`: if this
/// frame's picture was copied without the interface ([`graded_draw`]), the
/// picture is kept aside and the copy put in its place, and a texture of ours
/// for the pass to draw into again is made a render target. `None`: nothing
/// recorded.
pub(crate) fn regrade_begin(list: &HostList, shown: This) -> Option<Regrade> {
    if list.hudless() != 0 {
        return None;
    }
    let frame = crate::queue::presented();
    let graded = GRADED.load(Ordering::Relaxed);
    let (copied_in, of, without) = lock(&GRADED_FRAME).copy.take()?;
    if copied_in != frame || of != graded {
        return None;
    }
    let shown_texture = crate::resource::host_resource(shown)?;
    let picture = crate::resource::host_resource(graded as This)?.clone();
    let host_picture = crate::resource::host_copy(graded as This)?;
    let layout = layout_now(list, &host_picture)?;
    // SAFETY: a live texture.
    let shown_desc = unsafe { shown_texture.GetDesc() };
    if Some(shown_desc.Format) != crate::host::swap_format(shown_desc.Format) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                format = shown_desc.Format.0,
                "frame generation: the presented texture's format is not the swap chain's; the colour without \
                 the interface is not graded (said once)"
            );
        }
        return None;
    }
    let id = HUD_NEXT_ID.fetch_add(1, Ordering::Relaxed) + 1;
    let out = hudless_texture(shown_texture, id)?;
    let kept = graded_texture(&picture, GRADED_RING + GRADED_NEXT.load(Ordering::Relaxed) % GRADED_RING)?;
    // The barriers the list has queued run first: the layout above has them.
    list.note_gpu_work();
    crate::cardzones::own(list, CARD_COPY);
    use crate::barriers::{ACCESS_COPY_DEST, ACCESS_COPY_SOURCE, WHOLE, around, record_textures};
    use crate::host::transition;
    // The picture as the title left it, aside.
    let [to, back] = around(&picture, WHOLE, layout, ACCESS_COPY_SOURCE);
    record_textures(&list.list, std::slice::from_ref(&to));
    // SAFETY: an open list; the picture is a copy source, ours a destination of its size and format.
    unsafe { list.list.CopyResource(&kept, &picture) };
    record_textures(&list.list, std::slice::from_ref(&back));
    // The copy without the interface in its place.
    let [to, back] = around(&picture, WHOLE, layout, ACCESS_COPY_DEST);
    // SAFETY: an open list; our textures are in the states named.
    unsafe {
        list.list.ResourceBarrier(&[transition(&without, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
    }
    record_textures(&list.list, std::slice::from_ref(&to));
    // SAFETY: as above.
    unsafe { list.list.CopyResource(&picture, &without) };
    record_textures(&list.list, std::slice::from_ref(&back));
    // SAFETY: as above.
    unsafe {
        list.list.ResourceBarrier(&[
            transition(&without, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(&out, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET),
        ]);
    }
    Some(Regrade { out, id, shown: shown_texture.as_raw() as usize, picture, host_picture, layout, kept, without })
}

/// After the pass drew again into [`Regrade::out`]: the picture as the title
/// left it put back, and our texture taken by the present as the frame's
/// colour without the interface.
pub(crate) fn regrade_end(list: &HostList, r: Regrade) {
    use crate::barriers::{ACCESS_COPY_DEST, WHOLE, around, record_textures};
    use crate::host::transition;
    list.flush_pending_barriers();
    let [to, back] = around(&r.picture, WHOLE, r.layout, ACCESS_COPY_DEST);
    // SAFETY: an open list; our textures are in the states named.
    unsafe {
        list.list.ResourceBarrier(&[
            transition(&r.out, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(&r.kept, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE),
        ]);
    }
    record_textures(&list.list, std::slice::from_ref(&to));
    // SAFETY: an open list; the picture is a copy destination, ours a source of its size and format.
    unsafe { list.list.CopyResource(&r.picture, &r.kept) };
    record_textures(&list.list, std::slice::from_ref(&back));
    // SAFETY: as above.
    unsafe {
        list.list.ResourceBarrier(&[transition(&r.kept, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
    }
    list.keep(&r.out);
    list.keep(&r.kept);
    list.keep(&r.without);
    list.hold(Box::new(r.host_picture));
    let mut pending = lock(&HUD_PENDING);
    pending.retain(|c| r.id.saturating_sub(c.id) < 16);
    pending.push(Copied { id: r.id, target: r.shown, texture: r.out });
    drop(pending);
    list.mark_hudless(r.id);
    HUD_COUNTS[HUD_COPIES].fetch_add(1, Ordering::Relaxed);
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !ONCE.swap(true, Ordering::Relaxed) {
        tracing::info!("frame generation: the colour without the interface is graded by the title's last pass (first time)");
    }
}
