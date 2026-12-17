# Jord's Playset

**Current base: [LarpCity v1.3.1](https://github.com/larpcity/larp/releases/tag/v1.3.1)** (the final v1.3.1, AMD line,
`release/amd-v1.3.1`, commit `87f9017`). Each release names its base in its title, its notes and
`PLAYSET-BUILD.txt`; [CHANGELOG.md](CHANGELOG.md) lists the base of every release.

> For anyone on AMD who's interested. I've been playing story mode and improving on this myself for the past
> week. It's a bunch of works plus some of my own work mashed together into a build that I enjoy playing on,
> with the most stability, graphical fidelity and performance that fits my playstyle.
> — Jord

My personal build of [LarpCity (`larp`)](https://github.com/larpcity/larp), the compatibility layer that runs
an Xbox Series title natively on Windows from files you supply: LarpCity's official **AMD** line, the best
improvements from other forks and my own fixes. It stays on the newest LarpCity release, and I take in new
performance and visual improvements as they turn up.

## What this is

**My personal playset, focused on gameplay, not on the highest possible frame rate.** I play story mode with
FSR **Ultra quality** upscaling and **2x frame generation** on AMD's own frame-generation swap chain, the newer,
smoother frame generation. The picture stays close to native, frame pacing is even, and it plays very smooth and
looks incredible. If you're after the most fps at any cost, lower the upscaler mode or use another build. This one
is tuned for how the game feels and looks while you play.

**My PC (every release is played on it):** AMD Radeon **RX 9070 XT** 16 GB · AMD **Ryzen 7 7800X3D** · **32 GB**
RAM · Windows 11 · 2560x1440. On it: around **35 fps average** with **0.1% lows around 24-28 fps**, steady over
several hour-long story sessions, with the settings from before the 11 Dec sharper-distance update (not measured over a
full session with it yet). The starting settings and every number here are
for this PC. On other hardware, see [Test system](#test-system) and the [guide](docs/playset.md).

**This repository contains no game files, code or assets.** You need your own copy of the game. This project
is not affiliated with or endorsed by the game's developer or publisher, and it's not an official LarpCity
build. For LarpCity's own builds, go to [larpcity/larp](https://github.com/larpcity/larp/releases).

> Made for **AMD Radeon** on Windows (tested on an RX 9070 XT, see [Test system](#test-system)). It may run on other cards, but the defaults
> are chosen for AMD.

**Full guide: [docs/playset.md](docs/playset.md)** covers install, update, every feature, the starting settings,
changing defaults, troubleshooting and known issues. What changed in each release is in [CHANGELOG.md](CHANGELOG.md).

---

## What's in it

Based on **LarpCity v1.3.1** (AMD: `release/amd-v1.3.1`, commit `87f9017`).

| | What it does | From | Switch (default in the playset) |
|---|---|---|---|
| HUD-less FSR frame generation | The game's last pass draws the HUD into the picture before it grades it, so frame generation never got a picture without the HUD (grainy phone, icons and text in generated frames). The playset copies the picture before the HUD and grades it a second time, so AMD's frame generation gets a real HUD-less frame. | own | `LARP_FG_HUDLESS` (on) |
| Minimap zoom | Two rows in **F10**: zoom for the normal and for the expanded minimap, 0.75x to 3x. | own | F10, HUD tab |
| Map cursor | The mouse is captured again as soon as the world map closes (no cursor left over the game). A pad press hands the map cursor back to the game. | own | always |
| Overlay | The performance overlay counts the frames AMD's swap chain generates. | own | always |
| Driving camera | The vehicle camera's `auto` and `off` modes hold the camera only while the mouse was the last to look around; a pad's right stick gives it back to the game's auto-centre, and a small mouse dead zone keeps sensor noise from counting as looking. | own | always |
| FSR 4 frame generation on AMD's swap chain | AMD's frame-generation swap chain presents and paces the generated frames. Anti-Lag 2 is told which ones are generated. | [SousaTrashBin](https://github.com/SousaTrashBin/larp) | `LARP_FSR_FG_PROXY=1`, `LARP_FSR_FG_VERSION=4.0.2`, `LARP_ANTILAG2_FG=1` |
| Tree outline fix | No more black outlines around trees against the sky on AMD. | bobjoe400 (larpcity #3027 / PR #3535) | `LARP_KILLS_GO_ON=all` |
| FSR mip bias | Textures one step sharper under FSR upscaling (AMD's `log2(render/display)`). | egemego, via SousaTrashBin | `LARP_MIP_BIAS=auto-soft` |
| Anisotropic filtering floor | 16x filtering: sharper roads at flat angles. | larp-winner, via SousaTrashBin | `LARP_ANISOTROPY=16` |
| AMD driver crash workarounds | Leaves out three draws that AMD's driver loses the device on. | Jaxe, via SousaTrashBin | `LARP_AMD_LEAVE_OUT` (on for AMD) |
| Recording order | Recording threads take each frame's longest tasks first. | harp | `LARP_RECORD_ORDER` (on) |
| Async compute | harp's port keeps the game's async compute working with the extra recording threads. The playset turns it **off**: on AMD the game's compute work is faster on the graphics queue (GPU wait per frame ~4.8 → ~0.4 ms on an RX 9070 XT in normal play, far fewer long frames). | harp; off as SousaTrashBin and Port Gellhorn found | `LARP_ASYNC_COMPUTE=0` (`LARP_ASYNC_COMPUTE=` in `user.env` turns it back on) |
| Phone photos | Photos taken with the in-game phone camera were all black on AMD: the picture is now copied in a readable state. | [VODKA](https://github.com/skuza-oss/vodka) 0.3.2 | always |
| Water-edge halos | No more red, blue or purple outlines along water edges and around people over water. | hasmangreg & ivorycrayon (larpcity #1816), via VODKA | `LARP_ALIAS_OVERLAP_LIMIT` (on) |
| Fast camera turns | The game's ~330°/s limit on the camera's turn between frames is removed, so fast mouse turns give FSR full motion vectors (less ghosting). | SASKOMANDO (SAS CNF launcher 1.4.2, larpcity #3362), via VODKA | `LARP_TURN_LIMIT=1` keeps the limit |
| Mirror makeup | Makeup and other colour layers render right in mirrors and close-ups on AMD. | SousaTrashBin (larpcity #3260/#3261) | always |
| Depth of field and heat haze toggles | Two F10 Display rows to turn off the background blur and the shimmer over hot roads. Take effect on the next start. | Darner / TrustNo1 and VIda, via VODKA | `LARP_DEPTH_OF_FIELD=0`, `LARP_HEAT_HAZE=0` (both on by default) |
| CPU speedups | Fewer redundant buffer bindings, lock-free checks and cheaper lookups on the render thread. | [VODKA](https://github.com/skuza-oss/vodka) | always |
| Shader optimiser | VODKA's DXIL optimiser and fast-math: less work for the card per frame (about 31 → 38 fps at the same spot on an RX 9070 XT). The first start with it rebuilds every shader. | VODKA | `LARP_SHADER_OPT=vodka` (on; `LARP_SHADER_OPT=` in `user.env` turns it off) |
| AMD compiler crash fix | One compute shader that AMD's compiler crashed on in its optimised form (at every start, or a hang and a lost device later) is built without the optimiser. | own | always |
| Native 16-bit shader math | The game's half-precision sums, products and conversions run as halves on cards that support it, instead of through 32-bit floats. | [Port Gellhorn](https://github.com/luannzin/port-gellhorn) (luannzin) | `LARP_NATIVE_F16=1` (on) |
| Wave32 mesh shaders, shared reads | Mesh shaders written for the console's 32-wide waves are declared as such (RDNA 4 otherwise runs them 64 wide), and in compute shaders a read that is the same for every lane is made once per wave. | [SousaTrashBin](https://github.com/SousaTrashBin/larp) | `LARP_MESH_WAVE32=1`, `LARP_UNIFORM_LOADS=1` (both on) |
| Cheaper translated shaders | An exact two-instruction float split instead of integer divides (#5515), memory fences only at the barriers that need them (#5513), native bit-field reads, cheaper bit tests and 24-bit multiplies (#5516, #5519), one shared-memory atomic per wave (#3908). | larp upstream, via SousaTrashBin | always |
| Local light shadows | The full shadow pass for lamps and other local lights uses both halves of each tile instead of one, so no blocky shadows from it. | hodenbaer ([VODKA](https://github.com/skuza-oss/vodka) PR #2460), via VIctory Bogdy | always |
| Shadow cascades shader | A structured, optimised build of the tiled shadow cascades compute shader (41 KB instead of 173 KB). | jstBRA (larpcity #5603) | always |
| VODKA compute shaders | Hand-written replacements for eight of the game's compute shaders: GI probe sampling and its temporal accumulation, material masks, cloud density, raster classification, a radix sort and a fluid step (its volumetric fog march is left out: it caused ghosting on indoor fog). | [VODKA](https://github.com/skuza-oss/vodka) | always |
| GPU queue work | Merged and fewer global barriers per call (eyyun), a depth texture's twin only in the layouts it is used in (VODKA), read-only root descriptors marked static (Vezlin1, #5497), and streamed geometry made whole in card memory on 14 GB+ cards instead of tile-mapped (Vezlin1, #5499). | eyyun, VODKA, Vezlin1 | always (`LARP_GEOMETRY_WHOLE=0` keeps the tile mapping) |
| Small crash fixes | Upstream larp fixes #5466, #5473, #5488, #5490, #5504, #5522 (stale fog and cloud patches in open sky) and larpcity #3531 (water patch culling). | larp / larpcity, via VODKA 0.5.3 | always |
| FSR Ray Regeneration | AMD's denoiser on the game's reflections, with SousaTrashBin's fixes: every ray's hit distance, exact masks, the depth and jitter right, and the result kept past the game's own reflection smoothing. Off since v1.0.4: bright flashes on props when a scene comes into view, lagging reflections and about 9 fps. | SousaTrashBin | `LARP_FSR_RR=1` in `user.env` turns it on |
| Input and audio | 1:1 mouse camera, keyboard driving, audio heap kept in RAM, audio decoder priority. | LarpCity | `LARP_MOUSE_CAMERA=direct`, `LARP_KEYBOARD_DRIVING=1`, `LARP_AUDIO_LOCK=1`, `LARP_XMA_PRIORITY=2` |

**Starting settings:** a new install also starts with my F10 settings: FSR ultra quality, sharpening 0.6,
FSR frame generation 2x, 60 cap, Anti-Lag 2 on, vignette off, borderless, DualSense triggers. They're written
once, on the first start, and stay changeable in F10. An existing install keeps its own settings. Details and
reasons: [docs/playset.md section 6](docs/playset.md#6-starting-f10-settings).

The playset's default switches are in [`playset/playset.env`](playset/playset.env). Every LarpCity switch still works:
see [docs/environment-variables.md](docs/environment-variables.md).

---

## Test system

Every playset release is played on this PC before it goes out. It's also what the starting settings and the
performance numbers are for.

| | |
|---|---|
| Graphics card | AMD Radeon RX 9070 XT, 16 GB (RDNA 4: FSR 4 upscaling and frame generation) |
| Processor | AMD Ryzen 7 7800X3D (8 cores) |
| Memory | 32 GB |
| Windows | Windows 11 Pro 23H2 (build 22631) |
| AMD driver | 32.0.32029.2010 |
| Display | 2560x1440 |

**Recommended:** an RDNA 4 card (RX 9060 XT / 9070 / 9070 XT) for FSR 4. RX 6000 and 7000 cards work with FSR 3.1
(the playset falls back automatically). Cards with 8 GB should use `series-s.cmd` and lower settings: see
[docs/playset.md](docs/playset.md#6-starting-f10-settings). The game is CPU-bound on most PCs: a fast 8-core CPU
matters more than the card.

---

## Install

**New install (easiest):** download **`jords-playset-<version>-windows-amd-FULL.zip`**. It's LarpCity v1.3.1 (AMD) with the playset already in it.
1. Extract it anywhere, for example `C:\Games`. You get a `Larp` folder.
2. In `Larp`, run `configure.cmd` and pick your unpacked game folder (the one with `game_scarlett_master.exe`).
3. Start `series-x.cmd` (16 GB cards) or `series-s.cmd` (8-12 GB cards). Set your screen's resolution in F10.

**Already have LarpCity v1.3.1 (AMD) set up?** Download **`jords-playset-<version>-windows-amd.zip`** (playset files only) and extract it into the folder that *contains* your `Larp` folder, so it merges, replacing files. `Larp\bin\playset.env` should exist afterwards.

Right-click a downloaded zip, Properties, tick **Unblock**, before extracting: otherwise Windows can block the scripts.

The first start translates and compiles every shader again (once, slow), like after any new `larp.exe` that changes the
shader translation.

**Change a playset default** by putting it in your own `user.env` beside `options.ini`. That file is read
after the playset's, and no update replaces it. For example `LARP_ANISOTROPY=8`, or `LARP_ANISOTROPY=` with
nothing after it to turn the line off.

**Verify a download:** each release lists the SHA-256 of its zip and of `larp.exe`. In PowerShell:
`Get-FileHash .\the-file.zip -Algorithm SHA256`.

## Build it yourself

As LarpCity: Rust (the version in `rust-toolchain.toml`), then `cargo build --release -p larp`. The program is
`target\release\larp.exe`, and the replacement shaders are compiled into `target\shader-replace\`.
[`playset/make-release.ps1`](playset/make-release.ps1) builds the release zip.

## Updates

When LarpCity puts out a new AMD release, I merge it, carry the playset's changes over and test it in my own
playthrough before a playset release goes out. Improvements from other forks come in the same way: read,
merged, played, then released, with credit in the table above.

---

## Credits

- **[LarpCity](https://github.com/larpcity/larp)** and everyone in its
  [credits](docs/larpcity-readme.md#credits-contributors--license), and **VIctory**, which it builds on.
- **SousaTrashBin** ([SousaTrashBin/larp](https://github.com/SousaTrashBin/larp)), **skuza** ([VODKA](https://github.com/skuza-oss/vodka)),
  **luannzin** ([Port Gellhorn](https://github.com/luannzin/port-gellhorn)), **bobjoe400**, **egemego**, **harp**, **Jaxe**,
  **larp-winner**, **eyyun**, **Vezlin1**, **jstBRA**: the fork and upstream work listed above.
- LarpCity's original README is in [docs/larpcity-readme.md](docs/larpcity-readme.md).

## License

GPL-3.0-or-later, as LarpCity: see [LICENSE](LICENSE). The source of every playset release is this repository
at the release's tag.
