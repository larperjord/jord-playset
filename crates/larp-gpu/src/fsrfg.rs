//! AMD FSR frame generation: the second of [`crate::dlssfg`]'s two
//! generators, through AMD's runtime ([`crate::ffx`]), which runs the newest
//! version the card has (FSR 4's frame generation on the cards that have
//! it, else FSR 3.1's frame interpolation). It generates one frame to each
//! of the title's.
//!
//! It is driven by hand (`frame-interpolation-api.md`, "Dispatch frame
//! generation"): AMD's replacement swap chain is not made, since
//! [`crate::dlssfg`] shows and paces the pictures itself. The configuration
//! and the preparation name `FFX_FRAMEGENERATION_FLAG_NO_SWAPCHAIN_CONTEXT_NOTIFY`
//! (the generation has no flags), which keeps the
//! context off the swap chain, as AMD's sample does where it has no
//! replacement swap chain (`fsrapirendermodule.cpp`).
//!
//! A frame of the title's is given to it by three calls, in the order FSR 4
//! requires (`frame-interpolation-ml.md`, "Call order"), all recorded at the
//! title's present on [`crate::dlssfg`]'s list, on the graphics queue
//! (no asynchronous work): the configuration; the preparation, with the
//! frame's depth, motion vectors, jitter and camera, as the title gives
//! them to its own FidelityFX upscaler; and the generation, with the
//! title's picture in and the frame before it out. The three name one
//! frame number, one more than the last frame's: any other step, or a
//! reset, starts the generation anew.
//!
//! The context is not thread-safe (`frame-interpolation-api.md`, "Thread
//! safety"): it is made, used and destroyed under [`crate::dlssfg`]'s lock
//! of its presenting side.
//!
//! AMD's frame-generation swap chain (`LARP_FSR_FG_PROXY=1`, [`Proxy`]; from
//! SousaTrashBin/larp): instead of the above, AMD's replacement swap chain is
//! made in place of ours (as Intel's is for `crate::xefg`), the layer
//! configures and prepares the effect on the present's own list
//! ([`Proxy::before_present`]), and AMD dispatches the generation from its
//! own present ([`generation_callback`]) and paces the generated and the
//! title's frame itself. [`crate::dlssfg`]'s own presenting side then stays
//! out. `LARP_FSR_FG_VERSION` pins the effect's version on either path.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_FENCE_FLAG_NONE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST,
    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, ID3D12CommandQueue,
    ID3D12Device, ID3D12Fence, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FULLSCREEN_DESC, IDXGIFactory, IDXGISwapChain3, IDXGISwapChain4,
};
use windows::core::Interface;

use crate::ffx::{self, Header, OK, Resource};

/// `FfxApiCreateContextFramegenerationFlags`.
const MOTION_VECTORS_AT_OUTPUT: u32 = 1 << 1;
const MOTION_VECTORS_JITTERED: u32 = 1 << 2;
const DEPTH_INVERTED: u32 = 1 << 3;
const HIGH_DYNAMIC_RANGE: u32 = 1 << 5;

/// `FFX_FRAMEGENERATION_FLAG_NO_SWAPCHAIN_CONTEXT_NOTIFY`.
const NO_SWAP_CHAIN: u32 = 1 << 3;

/// `FFX_FRAMEGENERATION_VERSION`: the headers these descriptions are from
/// (4.0.2).
const HEADERS_VERSION: u32 = (4 << 22) | 2;

/// `FfxApiBackbufferTransferFunction`.
const TRANSFER_SRGB: u32 = 0;
const TRANSFER_PQ: u32 = 1;
const TRANSFER_SCRGB: u32 = 2;

/// `ffxCreateContextDescFrameGeneration`.
#[repr(C)]
struct CreateDesc {
    header: Header,
    flags: u32,
    display: [u32; 2],
    max_render: [u32; 2],
    format: u32,
}

/// `ffxCreateContextDescFrameGenerationVersion`.
#[repr(C)]
struct CreateVersion {
    header: Header,
    version: u32,
}

/// `FFX_FRAMEGENERATION_MAKE_VERSION`.
const fn make_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 22) | (minor << 12) | patch
}

/// `ffxOverrideVersion`.
#[repr(C)]
struct OverrideVersion {
    header: Header,
    id: u64,
}

/// The first of `offered` (id, name) whose name holds `asked`.
fn find_version(offered: &[(u64, String)], asked: &str) -> Option<(u64, String)> {
    offered.iter().find(|(_, name)| name.contains(asked)).cloned()
}

/// The version id `LARP_FSR_FG_VERSION` asks for (`3.1`, `4.0`, `3.1.6`, `4.0.2`:
/// the first version the runtime offers whose name holds it), if it names one
/// the card has. `None`: the runtime picks the newest, as without the switch.
fn pinned_version() -> Option<(u64, String)> {
    static PINNED: OnceLock<Option<(u64, String)>> = OnceLock::new();
    PINNED
        .get_or_init(|| {
            let asked = std::env::var("LARP_FSR_FG_VERSION").ok()?.trim().to_owned();
            if asked.is_empty() || asked.eq_ignore_ascii_case("default") {
                return None;
            }
            let offered = ffx::versions(ffx::CREATE_FRAMEGENERATION);
            let found = find_version(&offered, &asked);
            match &found {
                Some((_, name)) => {
                    tracing::info!(asked, version = %name, "FSR frame generation: version pinned by LARP_FSR_FG_VERSION")
                }
                None => tracing::warn!(
                    asked,
                    offered = ?offered.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(),
                    "FSR frame generation: LARP_FSR_FG_VERSION names no version the card offers; the newest is taken"
                ),
            }
            found
        })
        .clone()
}

/// `ffxConfigureDescFrameGeneration`.
#[repr(C)]
struct Configure {
    header: Header,
    swap_chain: *mut c_void,
    present_callback: *const c_void,
    present_callback_context: *mut c_void,
    generation_callback: *const c_void,
    generation_callback_context: *mut c_void,
    enabled: bool,
    allow_async: bool,
    hudless: Resource,
    flags: u32,
    only_generated: bool,
    rect: [i32; 4],
    frame: u64,
}

/// `ffxDispatchDescFrameGenerationPrepareV2`.
#[repr(C)]
struct Prepare {
    header: Header,
    frame: u64,
    flags: u32,
    list: *mut c_void,
    render: [u32; 2],
    jitter: [f32; 2],
    vectors_scale: [f32; 2],
    frame_ms: f32,
    reset: bool,
    near: f32,
    far: f32,
    fov: f32,
    meters: f32,
    depth: Resource,
    vectors: Resource,
    position: [f32; 3],
    up: [f32; 3],
    right: [f32; 3],
    forward: [f32; 3],
}

/// `ffxDispatchDescFrameGeneration`.
#[repr(C)]
struct Generate {
    header: Header,
    list: *mut c_void,
    picture: Resource,
    outputs: [Resource; 4],
    count: u32,
    reset: bool,
    transfer: u32,
    luminance: [f32; 2],
    rect: [i32; 4],
    frame: u64,
}

/// `FfxApiEffectMemoryUsage` and `ffxQueryDescFrameGenerationGetGPUMemoryUsage`.
#[repr(C)]
#[derive(Default)]
struct MemoryUsage {
    total: u64,
    aliasable: u64,
}

#[repr(C)]
struct MemoryQuery {
    header: Header,
    usage: *mut MemoryUsage,
}

// The headers' layouts on x64.
const _: () = {
    assert!(std::mem::size_of::<Resource>() == 48);
    assert!(std::mem::size_of::<CreateDesc>() == 40);
    assert!(std::mem::size_of::<Configure>() == 144);
    assert!(std::mem::size_of::<Prepare>() == 232);
    assert!(std::mem::size_of::<Generate>() == 312);
};

/// The context's creation flags for these inputs and pictures; a context
/// is made again when they change.
pub(crate) fn flags(depth_inverted: bool, vectors_jittered: bool, vectors_at_output: bool, picture: DXGI_FORMAT) -> u32 {
    let mut flags = 0;
    for (on, flag) in [
        (depth_inverted, DEPTH_INVERTED),
        (vectors_jittered, MOTION_VECTORS_JITTERED),
        (vectors_at_output, MOTION_VECTORS_AT_OUTPUT),
        (hdr(picture), HIGH_DYNAMIC_RANGE),
    ] {
        if on {
            flags |= flag;
        }
    }
    flags
}

/// The swap chain's colour space is left at DXGI's default, which for a
/// half-float picture is linear scRGB: the one picture format of ours that
/// is high dynamic range.
fn hdr(picture: DXGI_FORMAT) -> bool {
    picture == DXGI_FORMAT_R16G16B16A16_FLOAT
        || (picture == DXGI_FORMAT_R10G10B10A2_UNORM && crate::hdr::hdr_active())
}

fn transfer_and_luminance(picture: DXGI_FORMAT) -> (u32, [f32; 2]) {
    if picture == DXGI_FORMAT_R10G10B10A2_UNORM && crate::hdr::hdr_active() {
        (TRANSFER_PQ, [0.0, 10000.0])
    } else if picture == DXGI_FORMAT_R16G16B16A16_FLOAT {
        (TRANSFER_SCRGB, [0.0, 80.0])
    } else {
        (TRANSFER_SRGB, [0.0, 0.0])
    }
}

/// Why a context for pictures of `size` in the runtime's surface format
/// `format`, from inputs of `render` at most, is not asked of the runtime,
/// if it is not: a size of nothing, inputs larger than the pictures or a
/// format the runtime has no name for (0). What it would make of such a
/// description it does not always return as an error.
fn unfit_context(size: [u32; 2], render: [u32; 2], format: u32) -> Option<String> {
    let [w, h] = size;
    let [rw, rh] = render;
    if w == 0 || h == 0 || rw == 0 || rh == 0 {
        return Some(format!("a size of nothing (pictures {w}x{h}, inputs {rw}x{rh})"));
    }
    if rw > w || rh > h {
        return Some(format!("inputs of {rw}x{rh}, larger than the pictures of {w}x{h}"));
    }
    if format == 0 {
        return Some("a picture format the runtime has no name for".to_owned());
    }
    None
}

/// Why a frame is not given to a context made for pictures of `size` and
/// inputs of `max_render` at most, if it is not: its pictures and inputs
/// are not of the sizes the context was made for, or its depth or motion
/// vector texture is smaller than the part of it the frame uses (the
/// runtime would read outside it).
fn unfit_frame(
    size: [u32; 2],
    max_render: [u32; 2],
    frame: [u32; 2],
    render: [u32; 2],
    depth: [u32; 2],
    vectors: [u32; 2],
    picture: [u32; 2],
    output: [u32; 2],
) -> Option<String> {
    let fits = |inner: [u32; 2], outer: [u32; 2]| inner[0] <= outer[0] && inner[1] <= outer[1];
    let text = |s: [u32; 2]| format!("{}x{}", s[0], s[1]);
    if frame != size || picture != size || output != size {
        return Some(format!(
            "pictures of {} (ours {} and {}) given to a context made for {}",
            text(frame),
            text(picture),
            text(output),
            text(size)
        ));
    }
    if render[0] == 0 || render[1] == 0 || !fits(render, max_render) {
        return Some(format!("inputs of {} given to a context made for {} at most", text(render), text(max_render)));
    }
    if !fits(render, depth) || !fits(render, vectors) {
        return Some(format!(
            "inputs of {} in a depth texture of {} and a motion vector texture of {}",
            text(render),
            text(depth),
            text(vectors)
        ));
    }
    None
}

/// The width and height of a texture.
fn dims(texture: &ID3D12Resource) -> [u32; 2] {
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    [u32::try_from(desc.Width).unwrap_or(u32::MAX), desc.Height]
}

/// A frame generation context of the runtime's.
pub(crate) struct Context {
    handle: ffx::Context,
    /// The pictures' size and the largest inputs it was made for.
    size: [u32; 2],
    max_render: [u32; 2],
    /// The number of the next frame given to it.
    next: AtomicU64,
    /// The version the runtime runs for it, as it names it.
    pub(crate) provider: String,
    /// The card memory it took, in bytes (0: not said).
    pub(crate) memory: u64,
}

// SAFETY: the runtime's handle, used under [`crate::dlssfg`]'s lock.
unsafe impl Send for Context {}
// SAFETY: as above.
unsafe impl Sync for Context {}

impl Drop for Context {
    fn drop(&mut self) {
        let Some(api) = ffx::api() else { return };
        // Every list of ours that named the context has run (as for NGX's
        // feature, `crate::dlssfg`). The SDK's shutdown configures the
        // context off first to flush its replacement swap chain's work,
        // which there is none of here.
        // SAFETY: a context the runtime made.
        let result = unsafe { (api.destroy)(&mut self.handle, std::ptr::null()) };
        if result != OK {
            tracing::warn!(result, "FSR frame generation: the context could not be destroyed");
        }
    }
}

/// What one generation is given.
pub(crate) struct Frame<'a> {
    /// The swap chain the pictures are shown on.
    pub swap_chain: *mut c_void,
    /// Our copies of the frame's depth and motion vectors, in the state of
    /// a shader's read outside the pixel stage.
    pub depth: &'a ID3D12Resource,
    pub vectors: &'a ID3D12Resource,
    /// The title's picture, in the same state; and the generated one's
    /// texture, in the state of unordered access. Each is left as it was.
    /// On AMD's swap chain ([`Proxy`]) neither is read: AMD's present
    /// gives its own (no output).
    pub picture: Option<&'a ID3D12Resource>,
    pub output: Option<&'a ID3D12Resource>,
    pub size: [u32; 2],
    pub format: DXGI_FORMAT,
    pub render: [u32; 2],
    /// As the title gives them to its upscaler: jitter in render pixels,
    /// the motion vectors' scale to pixels, the two plane distances in its
    /// order and the vertical field of view in radians.
    pub jitter: [f32; 2],
    pub vectors_scale: [f32; 2],
    pub planes: [f32; 2],
    pub fov: f32,
    pub frame_ms: f32,
    pub reset: bool,
    /// The camera in the world: its position and its unit axes.
    pub position: [f32; 3],
    pub up: [f32; 3],
    pub right: [f32; 3],
    pub forward: [f32; 3],
    /// The colour without the interface, and the state it is in when the
    /// generation reads it; none: the configuration's input stays empty.
    pub hudless: Option<(&'a ID3D12Resource, u32)>,
}

impl Context {
    /// A context for pictures of `size` and `format`, from inputs of
    /// `render` at most, with creation `flags` ([`flags`]); `with_proxy`:
    /// for AMD's swap chain ([`Proxy`]).
    pub(crate) fn make(
        size: [u32; 2],
        format: DXGI_FORMAT,
        render: [u32; 2],
        flags: u32,
        with_proxy: bool,
    ) -> Result<Context, String> {
        let api = ffx::api().ok_or("no FidelityFX runtime")?;
        if ffx::device_removed() {
            return Err("the host device is removed".to_owned());
        }
        if let Some(why) = unfit_context(size, render, ffx::surface_format(format)) {
            return Err(format!("the context is not asked for: {why}"));
        }
        // One creation, with the chain made anew for it: the version of the
        // headers, the pinned version if any, the backend.
        let create = |pin: Option<u64>| -> Result<(u32, ffx::Context), String> {
            let mut backend = ffx::backend().ok_or("no host device")?;
            let mut over =
                OverrideVersion { header: Header { kind: ffx::OVERRIDE_VERSION, next: &mut backend.header }, id: pin.unwrap_or(0) };
            let after: *mut Header = if pin.is_some() { &mut over.header } else { &mut backend.header };
            let mut version =
                CreateVersion { header: Header { kind: ffx::CREATE_FRAMEGENERATION_VERSION, next: after }, version: HEADERS_VERSION };
            let mut desc = CreateDesc {
                header: Header { kind: ffx::CREATE_FRAMEGENERATION, next: &mut version.header },
                flags,
                display: size,
                max_render: render,
                format: ffx::surface_format(format),
            };
            let mut handle: ffx::Context = std::ptr::null_mut();
            // SAFETY: a chain of descriptions that live until the call returns;
            // no allocation callbacks.
            let result = unsafe { (api.create)(&mut handle, &mut desc.header, std::ptr::null()) };
            Ok((result, handle))
        };
        // With AMD's swap chain: the version `LARP_FSR_FG_VERSION` pins (FSR 4's
        // frame generation, as `4.0.2`), else 3.1, the swap chain's own; a refused
        // pin falls back to 3.1. Without it: the pin if any, else the runtime's pick.
        let proxy_fallback = if with_proxy {
            Some(
                ffx::versions(ffx::CREATE_FRAMEGENERATION)
                    .into_iter()
                    .find(|(_, name)| name.starts_with("3.1."))
                    .ok_or("no AMD 3.1 frame-generation effect for the AMD swap chain")?,
            )
        } else {
            None
        };
        let pinned = if with_proxy { pinned_version().or_else(|| proxy_fallback.clone()) } else { pinned_version() };
        let (mut result, mut handle) = create(pinned.as_ref().map(|(id, _)| *id))?;
        if result != OK || handle.is_null() {
            if !with_proxy && pinned.is_some() {
                // The pin refused: the runtime's own pick, as without the switch.
                tracing::warn!(result, "FSR frame generation: the pinned version was refused; made with the newest instead");
                (result, handle) = create(None)?;
            } else if let (Some((asked_id, asked)), Some((id, name))) = (&pinned, &proxy_fallback)
                && asked_id != id
            {
                tracing::warn!(result, asked = %asked, fallback = %name,
                    "FSR frame generation: the AMD swap chain refused the pinned effect; made with 3.1 instead");
                (result, handle) = create(Some(*id))?;
            }
        } else if let (true, Some((_, name))) = (with_proxy, &pinned) {
            tracing::info!(version = %name, "FSR frame generation: effect made for the AMD swap chain");
        }
        if result != OK || handle.is_null() {
            return Err(format!("the context could not be made (FidelityFX {result})"));
        }
        let provider = ffx::provider(&mut handle).unwrap_or_else(|| "?".to_owned());
        let mut usage = MemoryUsage::default();
        let mut query = MemoryQuery { header: Header::new(ffx::QUERY_FRAMEGENERATION_GPU_MEMORY_USAGE), usage: &mut usage };
        // SAFETY: a context the runtime made; it writes the usage.
        let memory = if unsafe { (api.query)(&mut handle, &mut query.header) } == OK { usage.total } else { 0 };
        Ok(Context { handle, size, max_render: render, next: AtomicU64::new(0), provider, memory })
    }

    /// Records the generation of the frame before `f`'s picture on `list`;
    /// Err: the call that failed and its code.
    /// On AMD's swap chain (`proxy`): the configuration names AMD's
    /// generation callback and the preparation is the last call; AMD's
    /// present generates.
    pub(crate) fn generate(
        self: &Arc<Self>,
        list: &ID3D12GraphicsCommandList,
        f: &Frame,
        proxy: Option<&mut Proxy>,
    ) -> Result<(), String> {
        let api = ffx::api().ok_or("no FidelityFX runtime")?;
        if ffx::device_removed() {
            return Err("the host device is removed".to_owned());
        }
        if proxy
            .as_ref()
            .and_then(|proxy| proxy.configured.as_ref())
            .is_some_and(|(active, _)| !Arc::ptr_eq(active, self))
        {
            return Err("the previous AMD presentation context is still attached".to_owned());
        }
        // AMD's swap chain gives its own picture and output at its present.
        let size_of = |texture: Option<&ID3D12Resource>, what: &str| match (texture, proxy.is_some()) {
            (Some(texture), _) => Ok(dims(texture)),
            (None, true) => Ok(f.size),
            (None, false) => Err(format!("no frame-generation {what} texture")),
        };
        let output = size_of(f.output, "output")?;
        let picture = size_of(f.picture, "picture")?;
        let unfit = unfit_frame(
            self.size,
            self.max_render,
            f.size,
            f.render,
            dims(f.depth),
            dims(f.vectors),
            picture,
            output,
        );
        if let Some(why) = unfit {
            return Err(format!("the frame is not given to the context: {why}"));
        }
        let frame = self.next.fetch_add(1, Relaxed);
        let rect = [0, 0, f.size[0] as i32, f.size[1] as i32];
        let mut handle = self.handle;
        let on_proxy = proxy.is_some();
        let flags = if on_proxy { 0 } else { NO_SWAP_CHAIN };
        let configure = Configure {
            header: Header::new(ffx::CONFIGURE_FRAMEGENERATION),
            swap_chain: f.swap_chain,
            present_callback: std::ptr::null(),
            present_callback_context: std::ptr::null_mut(),
            generation_callback: if on_proxy { generation_callback as *const c_void } else { std::ptr::null() },
            generation_callback_context: if on_proxy { handle } else { std::ptr::null_mut() },
            enabled: true,
            allow_async: false,
            hudless: f.hudless.map_or(Resource::NONE, |(texture, state)| ffx::resource(texture, state)),
            flags,
            only_generated: false,
            rect,
            frame,
        };
        // SAFETY: a context the runtime made and a description that lives
        // until the call returns.
        let result = unsafe { (api.configure)(&mut handle, &configure.header) };
        if result != OK {
            return Err(format!("configuring returned FidelityFX {result}"));
        }
        if let Some(proxy) = proxy {
            proxy.configured = Some((self.clone(), frame));
        }
        let prepare = Prepare {
            header: Header::new(ffx::DISPATCH_FRAMEGENERATION_PREPARE_V2),
            frame,
            flags,
            list: list.as_raw(),
            render: f.render,
            jitter: f.jitter,
            vectors_scale: f.vectors_scale.map(|v| if v == 0.0 { 1.0 } else { v }),
            frame_ms: f.frame_ms,
            reset: f.reset,
            near: f.planes[0],
            far: f.planes[1],
            fov: f.fov,
            // As AMD's sample: the runtime's own unit.
            meters: 0.0,
            depth: ffx::resource(f.depth, ffx::STATE_COMPUTE_READ),
            vectors: ffx::resource(f.vectors, ffx::STATE_COMPUTE_READ),
            position: f.position,
            up: f.up,
            right: f.right,
            forward: f.forward,
        };
        // SAFETY: as above; an open list of ours and live textures.
        let result = unsafe { (api.dispatch)(&mut handle, &prepare.header) };
        if result != OK {
            return Err(format!("the preparation returned FidelityFX {result}"));
        }
        if on_proxy {
            return Ok(());
        }
        let mut outputs = [Resource::NONE; 4];
        outputs[0] = ffx::resource(f.output.ok_or("no frame-generation output texture")?, ffx::STATE_UNORDERED_ACCESS);
        let (transfer, luminance) = transfer_and_luminance(f.format);
        let generate = Generate {
            header: Header::new(ffx::DISPATCH_FRAMEGENERATION),
            list: list.as_raw(),
            picture: ffx::resource(f.picture.ok_or("no frame-generation picture texture")?, ffx::STATE_COMPUTE_READ),
            outputs,
            count: 1,
            reset: f.reset,
            transfer,
            luminance,
            rect,
            frame,
        };
        // SAFETY: as above.
        let result = unsafe { (api.dispatch)(&mut handle, &generate.header) };
        if result != OK {
            return Err(format!("the generation returned FidelityFX {result}"));
        }
        Ok(())
    }
}

// AMD's frame-generation swap chain (`LARP_FSR_FG_PROXY=1`). Ported from
// SousaTrashBin/larp (GPL-3.0) v1.2.4-amd-full-4 by way of LarpCity v1.3.1 AMD;
// the integration follows `crate::xefg`'s swap chain here.

/// `ffxCreateContextDescFrameGenerationSwapChainForHwndDX12`,
/// `ffxDispatchDescFrameGenerationSwapChainWaitForPresentsDX12` and the swap
/// chain's version description.
const CREATE_SWAP_CHAIN: u64 = 0x0003_0006;
const WAIT_FOR_PRESENTS: u64 = 0x0003_0007;
const SWAP_CHAIN_VERSION: u64 = 0x0003_000B;

#[repr(C)]
struct CreateSwapChain {
    header: Header,
    swap_chain: *mut *mut c_void,
    hwnd: HWND,
    desc: *const DXGI_SWAP_CHAIN_DESC1,
    fullscreen: *const DXGI_SWAP_CHAIN_FULLSCREEN_DESC,
    factory: *mut c_void,
    queue: *mut c_void,
}

const _: () = assert!(std::mem::size_of::<CreateSwapChain>() == 64);

/// AMD's frame-generation swap chain is asked for (`LARP_FSR_FG_PROXY=1`).
pub(crate) fn proxy_requested() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("LARP_FSR_FG_PROXY").is_ok_and(|v| v.trim() == "1"))
}

/// AMD's swap chain presents in this run (a [`Proxy`] lives).
static PRESENTS: AtomicBool = AtomicBool::new(false);

/// AMD's swap chain presents in this run: [`crate::dlssfg`]'s own presenting
/// side stays out, as it does for Intel's (`crate::xefg::presents`).
pub(crate) fn proxy_presents() -> bool {
    PRESENTS.load(Relaxed)
}

/// When AMD's swap chain last generated a frame ([`now_ms`]; 0: never);
/// the version of the effect it runs.
static GENERATED_AT_MS: AtomicU64 = AtomicU64::new(0);
static RUNS: Mutex<Option<String>> = Mutex::new(None);

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// AMD's swap chain generated a frame in the last half second: it presents
/// the generated frames itself, so the layer's presents count only the title's.
pub(crate) fn proxy_generating() -> bool {
    let at = GENERATED_AT_MS.load(Relaxed);
    at != 0 && now_ms().saturating_sub(at) < 500
}

/// For the overlay: the effect's version and the frames shown to each of the
/// title's while AMD's swap chain generates (one generated: 2).
pub(crate) fn proxy_status() -> Option<(String, u32)> {
    proxy_generating().then(|| (RUNS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default(), 2))
}

/// The version of the effect AMD's swap chain last ran, if one was made.
pub(crate) fn proxy_version() -> Option<String> {
    RUNS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What the effect on AMD's swap chain was made for: made again when the
/// pictures or flags change or the inputs grow past it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Made {
    picture: (u32, u32, i32),
    render: [u32; 2],
    flags: u32,
}

impl Made {
    fn takes(&self, frame: &Made) -> bool {
        self.picture == frame.picture
            && self.flags == frame.flags
            && frame.render[0] <= self.render[0]
            && frame.render[1] <= self.render[1]
    }
}

/// Generations failed in a row before the swap chain stops generating for the run.
const PROXY_FAILURES_TO_GIVE_UP: u32 = 8;

/// The most textures of ours the colour without the interface is copied into, in turn.
const HUDLESS_RING: usize = 4;

/// AMD's frame-generation swap chain: the SDK owns interpolation and
/// presentation for it. Only the host presenter configures it, records for
/// it and drains it (under its lock).
pub(crate) struct Proxy {
    handle: ffx::Context,
    /// The swap chain made (AMD's), for turning generation off at the end.
    chain: Option<IDXGISwapChain3>,
    queue: ID3D12CommandQueue,
    device: ID3D12Device,
    /// The effect configured on the swap chain and the frame it was last
    /// configured for: kept alive until AMD's presenter is done with it.
    configured: Option<(Arc<Context>, u64)>,
    feature: Option<(Arc<Context>, Made)>,
    refused: Option<Made>,
    /// Ours, signalled behind each present that generated ([`Proxy::after_present`]).
    fence: ID3D12Fence,
    sent: u64,
    /// What the present's list and AMD's generation name, until our fence passes.
    retiring: Vec<(u64, Box<dyn std::any::Any + Send>)>,
    /// What this frame's present names, retired at [`Proxy::after_present`].
    pending: Vec<Box<dyn std::any::Any + Send>>,
    /// Our copies of the colour without the interface: each with the value
    /// of our fence after which it may be written again.
    hudless: Vec<(ID3D12Resource, u64)>,
    hudless_for: (u32, u32, i32),
    last: Option<Instant>,
    failures: u32,
    gave_up: bool,
}

// SAFETY: used under the host presenter's lock. AMD synchronizes its own presentation threads.
unsafe impl Send for Proxy {}

impl Proxy {
    /// AMD's swap chain for `hwnd`, in place of a plain one; Err: why not
    /// (the caller then makes its own).
    pub(crate) fn make(
        factory: &IDXGIFactory,
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        hwnd: HWND,
        desc: &DXGI_SWAP_CHAIN_DESC1,
    ) -> Result<(IDXGISwapChain3, Self), String> {
        ffx::prepare()?;
        let api = ffx::api().ok_or("no AMD FidelityFX runtime")?;
        if ffx::device_removed() {
            return Err("the host device is removed".to_owned());
        }
        let offered = ffx::versions(CREATE_SWAP_CHAIN);
        // The mature 3.1 presenter by default: the 4.0 presenter has a reported
        // device removal on this adapter family. `LARP_FSR_FG_SWAPCHAIN_VERSION`
        // (as `4.0`) asks for another; one not offered keeps 3.1.
        let asked = std::env::var("LARP_FSR_FG_SWAPCHAIN_VERSION")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("default"));
        tracing::info!(offered = ?offered.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(), asked = ?asked,
            "FSR frame generation: AMD swap chain versions");
        let found = asked
            .as_deref()
            .and_then(|a| find_version(&offered, a))
            .or_else(|| offered.iter().find(|(_, name)| name.starts_with("3.1.")).cloned());
        let Some((id, name)) = found else {
            return Err(format!("AMD's 3.1 swap chain is unavailable; offered {offered:?}"));
        };
        // SAFETY: plain object creation.
        let fence = unsafe { device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) }.map_err(|e| e.to_string())?;
        let mut version = CreateVersion { header: Header::new(SWAP_CHAIN_VERSION), version: make_version(4, 0, 0) };
        let mut pin = OverrideVersion { header: Header { kind: ffx::OVERRIDE_VERSION, next: &mut version.header }, id };
        let mut raw = std::ptr::null_mut();
        let mut create = CreateSwapChain {
            header: Header { kind: CREATE_SWAP_CHAIN, next: &mut pin.header },
            swap_chain: &mut raw,
            hwnd,
            desc,
            fullscreen: std::ptr::null(),
            factory: factory.as_raw(),
            queue: queue.as_raw(),
        };
        let mut handle = std::ptr::null_mut();
        // SAFETY: live factory, window, queue and descriptions for this call.
        let result = unsafe { (api.create)(&mut handle, &mut create.header, std::ptr::null()) };
        // SAFETY: the API returns one owned COM reference in the output.
        let chain = (!raw.is_null()).then(|| unsafe { IDXGISwapChain4::from_raw(raw) });
        let mut proxy = Self {
            handle,
            chain: None,
            queue: queue.clone(),
            device: device.clone(),
            configured: None,
            feature: None,
            refused: None,
            fence,
            sent: 0,
            retiring: Vec::new(),
            pending: Vec::new(),
            hudless: Vec::new(),
            hudless_for: (0, 0, 0),
            last: None,
            failures: 0,
            gave_up: false,
        };
        let (true, false, Some(chain)) = (result == OK, handle.is_null(), chain) else {
            return Err(format!("creating AMD's swap chain returned FidelityFX {result}"));
        };
        let chain = chain.cast::<IDXGISwapChain3>().map_err(|e| e.to_string())?;
        proxy.chain = Some(chain.clone());
        PRESENTS.store(true, Relaxed);
        tracing::info!(version = %name, "FSR frame generation: AMD swap chain created");
        Ok((chain, proxy))
    }

    /// Our fence's value its card work has passed (`u64::MAX`: the device is removed).
    fn reap(&mut self) -> u64 {
        // SAFETY: our live fence.
        let done = unsafe { self.fence.GetCompletedValue() };
        self.retiring.retain(|(value, _)| *value > done);
        done
    }

    /// Records this frame's preparation on `list` (the present's list, which
    /// runs before the present) and configures AMD's swap chain `chain` to
    /// generate at the present, when FSR frame generation is asked for and
    /// the frame has the upscaler's inputs; else generation is off for it.
    /// `hudless_source`: the picture before the title's interface planes, in
    /// the state of a copy's source on `list` now (none: the title draws its
    /// interface into the picture itself, or there is none).
    pub(crate) fn before_present(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        chain: &IDXGISwapChain3,
        size: [u32; 2],
        format: DXGI_FORMAT,
        hudless_source: Option<&ID3D12Resource>,
    ) {
        self.reap();
        if self.gave_up || ffx::device_removed() || !crate::dlssfg::fsr_proxy_wanted() {
            self.disable(chain);
            return;
        }
        let Some(inputs) = crate::dlssfg::take_for_fsr_proxy() else {
            self.disable(chain);
            return;
        };
        let Some([right, up, forward, position]) = inputs.axes else {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!("FSR frame generation: the AMD swap chain's frame has no camera of the upscaler's dispatch; presented as it is (said once)");
            }
            self.pending.push(inputs.hold);
            self.disable(chain);
            return;
        };
        let made = Made {
            picture: (size[0], size[1], format.0),
            render: inputs.render,
            flags: flags(inputs.depth_inverted, inputs.vectors_jittered, inputs.vectors_at_output, format),
        };
        if self.refused == Some(made) {
            self.pending.push(inputs.hold);
            self.disable(chain);
            return;
        }
        let mut fresh = false;
        if !self.feature.as_ref().is_some_and(|(_, m)| m.takes(&made)) {
            self.disable(chain);
            if let Some((old, _)) = self.feature.take() {
                // Until the lists and presents that named it have run.
                self.retiring.push((self.sent, Box::new(old)));
            }
            match Context::make([size[0], size[1]], format, made.render, made.flags, true) {
                Ok(context) => {
                    tracing::info!(
                        picture = format_args!("{}x{} format {}", size[0], size[1], format.0),
                        render = format_args!("{}x{}", made.render[0], made.render[1]),
                        flags = format_args!("{:#x}", made.flags),
                        version = %context.provider,
                        card_memory_mb = context.memory / (1 << 20),
                        "FSR frame generation: context made for the AMD swap chain"
                    );
                    *RUNS.lock().unwrap_or_else(|e| e.into_inner()) = Some(context.provider.clone());
                    self.feature = Some((Arc::new(context), made));
                    fresh = true;
                }
                Err(why) => {
                    tracing::error!(
                        picture = format_args!("{}x{} format {}", size[0], size[1], format.0),
                        render = format_args!("{}x{}", made.render[0], made.render[1]),
                        "FSR frame generation on the AMD swap chain: {why}; the title's frames are presented as they are"
                    );
                    self.refused = Some(made);
                    self.pending.push(inputs.hold);
                    return;
                }
            }
        }
        let Some(effect) = self.feature.as_ref().map(|(effect, _)| effect.clone()) else { return };
        let now = Instant::now();
        let frame_ms = self.last.replace(now).map_or(1000.0 / 60.0, |last| now.duration_since(last).as_secs_f32() * 1000.0);
        let reset = fresh || inputs.reset || self.configured.is_none();
        let hudless = hudless_source.and_then(|source| self.hudless_copy(list, source, size, format));
        let frame = Frame {
            swap_chain: chain.as_raw(),
            depth: &inputs.depth,
            vectors: &inputs.vectors,
            picture: None,
            output: None,
            size,
            format,
            render: inputs.render,
            jitter: inputs.jitter,
            vectors_scale: inputs.vectors_scale,
            planes: inputs.planes,
            fov: inputs.fov,
            frame_ms: frame_ms.clamp(1.0, 200.0),
            reset,
            position,
            up,
            right,
            forward,
            hudless: hudless.as_ref().map(|texture| (texture, ffx::STATE_COMPUTE_READ)),
        };
        let result = effect.generate(list, &frame, Some(self));
        // Named by the list, and by AMD's generation after the present.
        self.pending.push(inputs.hold);
        if let Some(texture) = hudless {
            self.pending.push(Box::new(texture));
        }
        match result {
            Ok(()) => self.failures = 0,
            Err(why) => {
                static SAID: AtomicBool = AtomicBool::new(false);
                if !SAID.swap(true, Relaxed) {
                    tracing::error!("FSR frame generation on the AMD swap chain: {why}; the frame is presented as it is (said once)");
                }
                self.disable(chain);
                self.failures += 1;
                if self.failures >= PROXY_FAILURES_TO_GIVE_UP {
                    self.gave_up = true;
                    tracing::error!(
                        "FSR frame generation on the AMD swap chain is off for the rest of the run: \
                         {PROXY_FAILURES_TO_GIVE_UP} generations failed in a row, the last: {why}"
                    );
                }
            }
        }
    }

    /// A copy of `source` (in a copy's source state on `list`) in one of our
    /// textures no list or generation still reads, recorded on `list` and
    /// left in the state of a shader's read outside the pixel stage.
    fn hudless_copy(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        source: &ID3D12Resource,
        size: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Option<ID3D12Resource> {
        let key = (size[0], size[1], format.0);
        if self.hudless_for != key {
            // The old ones are retired with what last named them.
            for (texture, value) in self.hudless.drain(..) {
                self.retiring.push((value, Box::new(texture)));
            }
            self.hudless_for = key;
        }
        let done = self.reap();
        let at = match self.hudless.iter().position(|(_, value)| *value <= done) {
            Some(at) => at,
            None if self.hudless.len() < HUDLESS_RING => {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: u64::from(size[0]),
                    Height: size[1],
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: D3D12_RESOURCE_FLAG_NONE,
                    ..Default::default()
                };
                let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                let mut made: Option<ID3D12Resource> = None;
                // SAFETY: plain object creation.
                unsafe {
                    self.device.CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        None,
                        &mut made,
                    )
                }
                .ok()?;
                self.hudless.push((made?, 0));
                self.hudless.len() - 1
            }
            None => return None,
        };
        let texture = self.hudless[at].0.clone();
        // Written again only after this frame's present has generated.
        self.hudless[at].1 = self.sent + 1;
        // SAFETY: an open list of the present's, `source` in a copy's source
        // state on it, and our texture at rest, which no list still reads.
        unsafe {
            list.ResourceBarrier(&[crate::host::transition(
                &texture,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
            list.CopyResource(&texture, source);
            list.ResourceBarrier(&[crate::host::transition(
                &texture,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            )]);
        }
        Some(texture)
    }

    /// Right after the present: AMD's generation was submitted on the
    /// graphics queue in it (no asynchronous work), so our fence behind it
    /// keeps the frame's inputs until it has run.
    pub(crate) fn after_present(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let value = self.sent + 1;
        // SAFETY: the proxy's graphics queue and our fence.
        match unsafe { self.queue.Signal(&self.fence, value) } {
            Ok(()) => {
                self.sent = value;
                for thing in self.pending.drain(..) {
                    self.retiring.push((value, thing));
                }
            }
            Err(error) => tracing::warn!(%error, "FSR frame generation: could not fence AMD interpolation"),
        }
    }

    /// Turns generation off on `chain`, once AMD's presenter is done with the
    /// effect: before a resize, at a window loss, and on frames not generated.
    pub(crate) fn disable(&mut self, chain: &IDXGISwapChain3) {
        let Some((effect, frame)) = self.configured.as_ref() else { return };
        let Some(api) = ffx::api() else { return };
        // SAFETY: the proxy and effect are live; this waits for their outstanding presents.
        let result = unsafe { (api.dispatch)(&mut self.handle, &Header::new(WAIT_FOR_PRESENTS)) };
        if result != OK {
            tracing::warn!(result, "FSR frame generation: waiting for AMD presents failed");
        }
        let off = Configure {
            header: Header::new(ffx::CONFIGURE_FRAMEGENERATION),
            swap_chain: chain.as_raw(),
            present_callback: std::ptr::null(),
            present_callback_context: std::ptr::null_mut(),
            generation_callback: std::ptr::null(),
            generation_callback_context: std::ptr::null_mut(),
            enabled: false,
            allow_async: false,
            hudless: Resource::NONE,
            flags: 0,
            only_generated: false,
            rect: [0; 4],
            frame: *frame,
        };
        let mut handle = effect.handle;
        // SAFETY: the effect is still live and the description lives through the call.
        let result = unsafe { (api.configure)(&mut handle, &off.header) };
        if result != OK {
            tracing::warn!(result, "FSR frame generation: disabling AMD presentation failed");
        } else {
            self.configured = None;
            // F10 no longer sees FSR generating (`crate::dlssfg::live`).
            crate::dlssfg::OBSERVED.clear();
        }
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        PRESENTS.store(false, Relaxed);
        if let Some(chain) = self.chain.take() {
            self.disable(&chain);
        }
        // Everything named by our lists and AMD's generations has run before
        // the effects go, and they go before the swap chain's context.
        if self.reap() < self.sent {
            // SAFETY: our fence; no event: waits until the value is reached.
            let _ = unsafe { self.fence.SetEventOnCompletion(self.sent, windows::Win32::Foundation::HANDLE::default()) };
        }
        self.retiring.clear();
        self.pending.clear();
        self.configured = None;
        self.feature = None;
        if let Some(api) = ffx::api().filter(|_| !self.handle.is_null()) {
            // SAFETY: owned SDK swap-chain context; the presenter has drained its work.
            unsafe { (api.destroy)(&mut self.handle, std::ptr::null()) };
        }
    }
}

/// AMD invokes this with its own command list, input back buffer and output
/// from its present; its presenter controls when the resulting real and
/// generated frames appear.
unsafe extern "C" fn generation_callback(params: *mut Header, effect: *mut c_void) -> u32 {
    let Some(api) = ffx::api() else { return ffx::ERROR };
    let mut effect = effect;
    // SAFETY: the SDK supplies the dispatch description and the host keeps the effect alive.
    let result = unsafe { (api.dispatch)(&mut effect, params) };
    if result == OK {
        GENERATED_AT_MS.store(now_ms(), Relaxed);
        crate::dlssfg::amd_generated();
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!("FSR frame generation: AMD swap chain dispatched its first generated frame"));
    } else {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::warn!(result, "FSR frame generation: AMD swap-chain generation failed"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Made, find_version, make_version, unfit_context, unfit_frame};

    #[test]
    fn a_pinned_version_is_the_first_offered_name_holding_it() {
        let offered = vec![(7, "4.0.2 *".to_owned()), (5, "3.1.6".to_owned()), (4, "3.1.5".to_owned())];
        assert_eq!(find_version(&offered, "3.1"), Some((5, "3.1.6".to_owned())));
        assert_eq!(find_version(&offered, "4.0.2"), Some((7, "4.0.2 *".to_owned())));
        assert_eq!(find_version(&offered, "3.1.5"), Some((4, "3.1.5".to_owned())));
        assert_eq!(find_version(&offered, "5.0"), None);
        assert_eq!(make_version(4, 0, 2), (4 << 22) | 2);
    }

    #[test]
    fn the_swap_chains_effect_takes_smaller_inputs_of_the_same_pictures() {
        let made = Made { picture: (2560, 1440, 28), render: [1712, 960], flags: 0xc };
        assert!(made.takes(&made));
        assert!(made.takes(&Made { render: [1280, 720], ..made }));
        assert!(!made.takes(&Made { render: [1968, 1104], ..made }));
        assert!(!made.takes(&Made { picture: (3840, 2160, 28), ..made }));
        assert!(!made.takes(&Made { flags: 0x2c, ..made }));
    }

    #[test]
    fn a_context_is_asked_only_for_sizes_and_a_format_it_can_take() {
        // The run that crashed: 2560x1440 pictures (R8G8B8A8_UNORM, 10 to
        // the runtime) from FSR Quality's 1712x960.
        assert_eq!(unfit_context([2560, 1440], [1712, 960], 10), None);
        assert_eq!(unfit_context([2560, 1440], [2560, 1440], 10), None);
        assert!(unfit_context([0, 1440], [1712, 960], 10).is_some());
        assert!(unfit_context([2560, 1440], [1712, 0], 10).is_some());
        assert!(unfit_context([1712, 960], [2560, 1440], 10).is_some());
        assert!(unfit_context([2560, 1440], [1712, 960], 0).is_some());
    }

    #[test]
    fn a_frame_is_given_only_as_the_context_was_made() {
        let (size, render) = ([2560, 1440], [1712, 960]);
        // Inputs in textures of the render size or larger (the part the
        // frame uses at their top left), motion vectors at either size.
        assert_eq!(unfit_frame(size, render, size, render, render, render, size, size), None);
        assert_eq!(unfit_frame(size, render, size, render, size, size, size, size), None);
        assert_eq!(unfit_frame(size, render, size, [1280, 720], render, render, size, size), None);
        // Pictures of another size than the context's, or ours not of it.
        assert!(unfit_frame(size, render, [3840, 2160], render, render, render, size, size).is_some());
        assert!(unfit_frame(size, render, size, render, render, render, [3840, 2160], size).is_some());
        assert!(unfit_frame(size, render, size, render, render, render, size, render).is_some());
        // Inputs past the most the context was made for, or of nothing.
        assert!(unfit_frame(size, render, size, [1968, 1104], size, size, size, size).is_some());
        assert!(unfit_frame(size, render, size, [0, 960], render, render, size, size).is_some());
        // A depth or motion vector texture smaller than the part used.
        assert!(unfit_frame(size, render, size, render, [1280, 720], render, size, size).is_some());
        assert!(unfit_frame(size, render, size, render, render, [1712, 720], size, size).is_some());
    }
}
