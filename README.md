# Jord's Playset

**Version 2.1: on VODKA v0.9.2** (by skuza, tag `v0.9.2`, commit `330ec30`), the last version of VODKA: the project
ended in December 2026 and its GitHub repository is no longer available, so links to `skuza-oss/vodka` on this page may
not open. VODKA's source and history are in this repository. The 1.x line on LarpCity v1.3.1 is kept on the
[`larpcity-1.x`](https://github.com/larperjord/jord-playset/tree/larpcity-1.x) branch, and its last release,
[v1.0.4](https://github.com/larperjord/jord-playset/releases/tag/playset-v1.0.4), stays available.

My personal build of VODKA, a fork of `larp`, the compatibility layer that
runs an Xbox Series title on Windows from files you supply: VODKA 0.9.2, a few fixes I carry over from my 1.x
builds and from other forks, and the switches and settings I play with.

**This repository contains no game files, code or assets.** You need your own copy of the game. This project is
not affiliated with or endorsed by the game's developer or publisher, and it's not an official VODKA build.

## What this is

**My personal playset for playing story mode: visual fidelity first, at a stable, playable frame rate.** The game
renders at **native resolution, with no upscaling**. FSR only does the anti-aliasing at full resolution (F10 calls
that mode "Native"), and 2x frame generation runs on AMD's own frame-generation swap chain. The defaults in this
package are my own play settings for an **AMD Radeon RX 9070 XT (16 GB) at 2560x1440**. On other hardware, change the rows listed under
[Change the defaults](#change-the-defaults).

**About the fps numbers on this page:** they are real, rendered frames at native resolution. Generated frames are never
counted. Unless it says otherwise, 2x frame generation was on while I measured, so about twice as many frames reach the
screen. Frame generation itself costs some GPU time, so with it off the same scene may run a few fps higher.

> Made for **AMD Radeon** on Windows and only tested on an RX 9070 XT. VODKA itself calls its Radeon support
> experimental. It may run on other cards, but the defaults are chosen for AMD.

## What 2.1 brings

- **The base moved from VODKA 0.8.1 to 0.9.2.** [VODKA's changelog](CHANGELOG.md) lists everything; the parts that matter
  most to me are faster texture streaming while driving, fixes for dark tiles in local shadows and for light rings on
  concrete roads, and DualSense support (adaptive triggers, haptics, light bar, speaker, button remapping).
- **Faster than my own VODKA 0.9.0 build** (never released) in one benchmark scene, on an RX 9070 XT at native 1440p
  with 2x frame generation: 43-44 against 38-39 rendered fps standing still, and 45 against 39-40 while turning the
  camera (two runs each). I haven't measured it against 2.0.2.
- **Phone photos taken in HDR** should no longer look washed out.
- Four of my additions are gone because VODKA 0.9.2 has its own: the frame-rate cap, 16x anisotropic filtering, the
  priority for render targets and the night window flicker fix.

I've benchmarked this version but not played it for hours yet.

## What changed from 1.x to 2.0

- **The base moved from LarpCity v1.3.1 to VODKA 0.8.1.** VODKA already has much of what the 1.x line added by
  hand (its shader optimiser, compute shader replacements and more).
- **Faster in my test:** on an RX 9070 XT at native 1440p, frame generation off, in one benchmark scene,
  2.0.0 ran at 45.9 fps and the 1.0.4 build at 39.8 fps (one run each, so about 15%).
- **Glass and window reflections** that are missing in the 1.0.4 build are there.
- **A different package:** a complete portable folder with `vodka.exe` instead of files laid over a LarpCity
  install. The runtimes come from VODKA's own downloader (see [Install](#install)).
- Some 1.x switches are gone because VODKA has no such switch (native 16-bit math, wave32 mesh shaders, shared
  reads, Anti-Lag 2 markers, Ray Regeneration, keyboard driving and mouse camera switches).

## What it adds over VODKA 0.9.2

| | What it does | From | Switch |
|---|---|---|---|
| Whole geometry on big cards | Streamed geometry committed whole on 14 GB+ cards. The playset turns it **off** to save video memory. | Vezlin1 (larp #5499) | `LARP_GEOMETRY_WHOLE` (playset: `0`) |
| FSR frame generation on AMD's swap chain | AMD's frame-generation swap chain presents and paces the generated frames; the FSR frame generation version can be pinned. | SousaTrashBin, iceboerg00 | `LARP_FSR_FG_PROXY` (playset: `1`), `LARP_FSR_FG_VERSION` (playset: `4.0.2`) |
| Overlay | F9 counts the frames AMD's swap chain generates. | SousaTrashBin, LarpCity | always |
| HUD-less frame generation | Frame generation gets the picture before the HUD is drawn into it, so the HUD isn't smeared into generated frames. | SophieTheDoe, gamingwithhomie, LarpCity; ported by me | `LARP_FG_HUDLESS` (on; `0` off) |
| Minimap zoom | Two F10 rows: zoom for the normal and the expanded minimap. | own (from 1.x) | F10 |
| Free video memory (F12) | F12 has the layer give back what it can of the card's memory for about 12 seconds (spare heaps, copy slabs, kept mip levels, frame generation's idle copies). It freed 540 to 615 MB each time I measured. Not passed to the game. | own | F12 |
| Memory the system moved off the card | When the card goes past its budget, memory Windows moves from the card to the PC's memory is counted as the card's own, so the layer trims instead of filling the room that seems free. | own | `LARP_DEMOTION_PRESSURE` (on; `0` off) |
| First person on foot, third person in vehicles | VODKA's first-person view (F7) can hand over to the game's own third-person camera in any vehicle seat and come back on foot (F10, Camera, "First-person view in vehicles"; needs mouse and keyboard support, which is on by default). Cutscenes keep the game's own view (new in 2.0.1, not yet checked in game). | own | F10, `LARP_FIRST_PERSON_VEHICLES` |
| Rain fix on by default | VODKA's own rain fix (missing free-roam rain brought back), switched on in the starting settings. Missions and cutscenes keep their own rain. | kGierek, Enlil, KetcappDev (in VODKA) | F10 (Effects, "Rain fix") |
| Siren brightness and reach | Two F10 rows (Graphics, Effects) scale how strongly and how far police light bars light their surroundings, 1x to 4x, live. The values reach the game's lights; how much of it you see is not measured yet, and I could hardly tell in play so far. Game build 1.0.2.1 only. The hook point was found through the source comments of [Menyoo DX12](https://github.com/joeplenty/menyoo-dx12) (MIT). | own | F10, `LARP_SIREN_LIGHTS` (playset: `2`), `LARP_SIREN_RANGE` |
| Time of day | An F10 row (Graphics, Effects) moves the game's clock on to a chosen hour, once, when you change it in play. Saving keeps the new time. Game build 1.0.2.1 only. | own | F10 |
| First person from a DualSense | The mute button switches first person, as F7 does. The game never uses that button. VODKA 0.9.2 can also use it to mute the controller's speaker; that is off by default. | own | always |
| First-person crosshair | A crosshair drawn by the layer in first person: off, while aiming, or always. | own | F10 (Display, Camera) |
| Phone photos in HDR | Photos taken with the in-game phone lose the grey veil HDR output put on them. | own | `LARP_PHONE_PHOTO_SDR` (on; `0` off) |

## Requirements

- Windows 10 or 11, 64-bit.
- **A processor with AVX2 (x86-64-v3)**: built like VODKA's own releases, so it does not start on older CPUs.
- A Direct3D 12 card and driver as [VODKA requires](docs/vodka-readme.md#requirements) (mesh shaders, Shader
  Model 6.6, enhanced barriers, 8 GB or more of video memory). Tested here only on an RX 9070 XT.
- Beside `vodka.exe`: the **Microsoft Direct3D 12 Agility SDK 1.620.2** (`D3D12\`) and **AMD FidelityFX SDK
  2.4.0** (`fsr\`). The playset doesn't ship or download them; VODKA's `scripts\get-runtimes.ps1`, included in
  the zip, downloads them from the vendors and checks each file's hash.

## Install

1. Download `jords-playset-<version>-windows-amd.zip` and `SHA256SUMS-<version>.txt`. Check the hash:
   `Get-FileHash .\jords-playset-<version>-windows-amd.zip -Algorithm SHA256`. Right-click the zip, Properties,
   tick **Unblock**, then extract it to a writable folder outside the game's folder. You get `JordsPlayset\`.
2. In that folder, open PowerShell and get the runtimes:
   `powershell -ExecutionPolicy Bypass -File scripts\get-runtimes.ps1 -Components D3D12,FSR`
3. Run `configure.cmd` and pick your unpacked game folder (the one with `game_scarlett_master.exe`).
4. Start `play.cmd` (Xbox Series X profile; `play-series-s.cmd` for the Series S profile on 8-12 GB cards).

The first start translates and compiles every shader (once, slow). Everything stays in the folder: `cache\`
(shader cache), `data\` (saves and settings), `logs\play.log`. A new install starts with my F10 settings
(`playset\playset-settings.ini`); after that F10 writes to `data\7952987A\settings.ini` and the playset never
touches it again.

**Coming from 1.x:** set up 2.0 in a new folder as above and copy your saves (`Larp\data\7952987A\saves`) into
`JordsPlayset\data\7952987A\saves` before the first start. Back them up first. The 1.x shader cache can't be
reused.

The `vodka-launcher.exe` from VODKA's own release isn't part of the playset: its updater would replace the
playset's `vodka.exe` with VODKA's.

## Change the defaults

`playset\playset.env` holds the switches I play with, one comment each. Put your own lines in `user.env` beside
`vodka.exe` (start from `user.example.env`): it's read afterwards, and no update replaces it. `NAME=` with
nothing after it switches a playset default off.

Rows you'll most likely want to change on other hardware:

| Row | Playset | Change it to |
|---|---|---|
| `LARP_RESOLUTION` | `2560x1440` | Your screen's size (the list is in `playset.env`). VODKA takes the output size only from this. |
| `PLAYSET_CARD_BUDGET_MB` | `12800` | 1 to 1.5 GB under your card's budget (F9 overlay, VRAM row). Empty: the system's budget. Tuned for a 16 GB card reporting about 14.1 GB; it only acts when it's lower than the system's budget. Passed to `vodka.exe` as `--card-budget`. |
| Frame generation | 2x, FSR | F10. Off if your card has no FSR frame generation or you prefer the lower latency. Without an AMD card, also put `LARP_FSR_FG_PROXY=` in `user.env`. |
| Frame-rate cap | 240 | F10 (30, 40, 60, 120, 240). |

All defaults:

| Switch | Playset | What it does |
|---|---|---|
| `LARP_RESOLUTION` | `2560x1440` | Output size. |
| `PLAYSET_CARD_BUDGET_MB` | `12800` | Card memory budget (`--card-budget`), against the video memory build-up below. |
| `LARP_COPY_SLAB_BUDGET` | `1` | Copy slabs only grow while the card has room under the budget (VODKA's own switch, off upstream). |
| `LARP_GEOMETRY_WHOLE` | `0` | Streamed geometry stays tile-mapped on every card. |
| `LARP_ASYNC_COMPUTE` | `0` | Async compute off: it was faster on my RX 9070 XT in the 1.x builds (VODKA has it on). |
| `LARP_FSR_FG_PROXY` | `1` | FSR frame generation on AMD's frame-generation swap chain. |
| `LARP_FSR_FG_VERSION` | `4.0.2` | FSR 4 frame generation (3.1 where 4 is refused). |
| `LARP_MIP_BIAS` | `auto-soft` | Textures one step sharper while FSR is on (egemego). |
| `LARP_KILLS_GO_ON` | `all` | Tree outlines against the sky fixed on AMD (bobjoe400). Part of the shader cache. |
| `LARP_HDR` | `1` | HDR10 output, SDR when Windows HDR is off. Locks F10's HDR row while set. |
| `LARP_DS_TOUCHPAD` | `map` | DualSense touchpad pans and zooms the map only. |
| `LARP_NO_MODS` | `1` | Native mods are not loaded. |
| `LARP_D3D12_DRED` | `1` | A GPU crash's log names where the card stopped. Costs a little speed; any value turns it on, so remove it with `LARP_D3D12_DRED=`. |
| `LARP_SIREN_LIGHTS` | `2` | What "default" stands for in F10's two siren rows. The starting settings set both rows to 4x. |

Off unless you set it: `LARP_FIRST_PERSON_TRACE=1` logs each first-person camera decision (for reporting a scene
that shows the wrong view).

Starting F10 settings (new installs only): native resolution with FSR anti-aliasing (no upscaling), sharpening 0.4, FSR frame generation 2x,
240 fps cap, motion blur on, vignette off, HDR peak 500 nits, HDR brightness 55 and black level 55 (set these three
for your own screen), rain fix on, performance alerts off, siren brightness and reach 4x, first person off (F7 turns it on) with third person in vehicles and a field of view of 94,
volumetrics ultra, imposters high, distant texture distance 4, texture upgrades a frame 40, texture level bias
-0.5, minimap zoom 1.75x / 2.5x expanded.

Starting bindings (new installs only, `playset\playset-bindings.ini`): VODKA's default keys with the vehicle
camera's auto-center on `on` (the camera follows the car as on the console) in place of `auto`. F8 cycles it.
Other keys: F7 (or the DualSense's mute button) first person, F9 overlay, F10 menu (Create + Options on a DualSense), F12 free video memory.

## Known problems

- **Half the frame rate after the renderer is remade:** after the game remakes its renderer during a session
  (changing the upscaler mode, switching motion blur, or any F10 row that says the title makes its renderer's
  resources again), the frame rate can drop to about half (about 20 rendered fps from about 40 on my RX 9070 XT
  at native 1440p with frame generation on) and stay there until a restart. Change those rows before you start
  playing, or restart after changing them. F12 doesn't bring the frame rate back in this state.
- **The same can happen when the card fills up.** On 2026-12-22 the frame rate went from about 40-50 to 22 rendered fps in the
  same second video memory passed the 13400 MB budget, and stayed there after the memory was freed. The cause isn't
  proven. The budget has been 12800 MB since 2.0.2, but it isn't solved: don't count on 2.1 fixing it. A restart
  clears it.
- **Video memory build-up:** video memory still climbs over a session (upstream
  [VODKA issue #4053](https://github.com/skuza-oss/vodka/issues/4053)). The card budget and copy slab rows
  above delay it; F12 helped once when the card had just gone past its budget.
- One AMD driver hang was seen in testing.
- First person: locked dialogue scenes that aren't real cutscenes still show first person. Being worked on.

Release notes for each version: [releases](https://github.com/larperjord/jord-playset/releases).

## Build it yourself

Install what [VODKA's build instructions](docs/vodka-readme.md#build-from-source) list for the runtime (Rust
from `rust-toolchain.toml`, Visual Studio Build Tools with the C++ x64 workload and Windows SDK, an x64 DXC),
then run:

    powershell -NoProfile -ExecutionPolicy Bypass -File playset\make-release.ps1 -Version <version>

It builds `vodka.exe` as VODKA's release script does (`-C target-cpu=x86-64-v3`, fat LTO, `--locked`) into
`target\playset`, with `--remap-path-prefix` so no local folder ends up in the program, collects the
replacement shaders from `target\shader-replace` (without the retired ones), and writes the zip and its
checksums to `dist\playset\`. It downloads nothing. VODKA's own `scripts\build-release.ps1` still works for
VODKA's package with the launcher.

## Credits

- **[VODKA](https://github.com/skuza-oss/vodka)** by **skuza** and everyone in its
  [credits](docs/vodka-readme.md#license-and-credits), and **[VIctory](https://github.com/Marvisak/VIctory)**
  by Marvisak, which it builds on.
- **[LarpCity](https://github.com/larpcity/larp)**: the 1.x base, the frame-rate cap fix (#3563) and the
  HUD-less frame generation and overlay code ported here.
- **SousaTrashBin** ([SousaTrashBin/larp](https://github.com/SousaTrashBin/larp)): FSR frame generation on
  AMD's swap chain, the overlay count, and the anisotropic filtering port.
- **kGierek**, **Enlil** and **KetcappDev**: the rain fix in VODKA that the playset switches on.
- **BUZZARDGTA**: the night window flicker barrier ([VODKA PR #4360](https://github.com/skuza-oss/vodka/pull/4360)).
- **Vezlin1** (whole geometry), **larp-winner** (anisotropic filtering), **iceboerg00** (FSR frame generation
  version pin), **SophieTheDoe** and **gamingwithhomie** (HUD-less capture and its switch), **bobjoe400**
  (tree outlines) and **egemego** (FSR mip bias).
- The 1.x line on [`larpcity-1.x`](https://github.com/larperjord/jord-playset/tree/larpcity-1.x) credits the
  forks used there.
- VODKA's original README is in [docs/vodka-readme.md](docs/vodka-readme.md).

## License

GPL-3.0-or-later, as VODKA: see [LICENSE](LICENSE). The source of every playset release is this repository at
the release's tag (`playset-v<version>`).
