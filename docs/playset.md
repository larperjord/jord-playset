# Jord's Playset: the full guide

Everything the playset adds to LarpCity, how to install and update it, how to change or switch off each part,
and what to check when something goes wrong. The short version is in the [README](../README.md).

- [1. What the playset is](#1-what-the-playset-is)
- [2. Install](#2-install)
- [3. Update](#3-update)
- [4. What's in it, in detail](#4-whats-in-it-in-detail)
- [5. Changing the defaults](#5-changing-the-defaults)
- [6. Starting F10 settings](#6-starting-f10-settings)
- [7. Troubleshooting](#7-troubleshooting)
- [8. Known issues](#8-known-issues)
- [9. Reporting a problem](#9-reporting-a-problem)
- [10. What the playset never contains](#10-what-the-playset-never-contains)

---

## 1. What the playset is

The build I play myself, published as it is. **It's focused on gameplay, not on the highest frame rate:** FSR
Ultra quality upscaling and 2x frame generation on AMD's own, smoother frame-generation swap chain. The picture
stays close to native and the pacing is even. It plays very smooth and looks great, which matters more to me than a
higher number on the counter. For the most fps at any cost, lower the upscaler mode (Quality or Balanced) in F10.
 It's three things on top of each other:

1. **LarpCity's AMD line.** The base is LarpCity's newest AMD release (see [CHANGELOG](../CHANGELOG.md) for
   which one). Everything in LarpCity works as its own docs say.
2. **The best of other forks.** Fixes and features from other LarpCity/larp forks, read and tested before
   they go in, with their authors credited.
3. **My own fixes.** HUD-less frame generation, minimap zoom, map cursor, driving camera and overlay fixes.

On top of that, the playset turns on a set of switches by default (`bin\playset.env`), so the build plays the
way I play it without anyone having to look up switches.

**Performance on my PC:** around 35 fps average, with 0.1% lows around 24-28 fps, over several hour-long
story sessions. That's at 2560x1440 with FSR Ultra quality and the [starting settings](#6-starting-f10-settings) from before
the 11 Dec sharper-distance update (not measured over a full session with it yet),
on an RX 9070 XT with a Ryzen 7 7800X3D and 32 GB (the [test system](../README.md#test-system)). Your numbers depend on your card, CPU and settings.

It's made and tested on **AMD Radeon** (RX 9070 XT, Ryzen 7 7800X3D, 32 GB, Windows 11; the full [test system](../README.md#test-system)). The playset's own code also runs on other
cards, but its defaults (AMD's frame-generation swap chain, the AMD crash workarounds) are for AMD.

---

## 2. Install

You need your own copy of the game, unpacked, as LarpCity's
[quick start](setup-and-quickstart.md) describes.

**Easiest: the FULL zip.** Download **`jords-playset-v<version>-windows-amd-FULL.zip`** from the
[Releases](https://github.com/larperjord/jord-playset/releases). It's LarpCity's AMD package with the playset
already in it.

1. Right-click the zip, Properties, tick **Unblock**, OK (otherwise Windows can block the scripts).
2. Extract it anywhere, for example `C:\Games`. You get a `Larp` folder.
3. In `Larp`, run `configure.cmd` and pick your unpacked game folder.
4. **Start** with `series-x.cmd` (16 GB cards) or `series-s.cmd` (8-12 GB cards). The console window shows
   `playset defaults: ...\bin\playset.env` and, on a new install, `playset starting settings: ...`.
5. **First start:** the shaders compile, once, behind the counter at the top of the window (10-30 minutes).
   Your input is held until it reaches 100%. Then press Enter or Start on the grey screen.
6. Set your screen's resolution in F10 and restart once.

**Already have the matching LarpCity version set up?** Download **`jords-playset-v<version>-windows-amd.zip`**
(the playset's files only) and extract it into the folder that *contains* your `Larp` folder, so the two
`Larp` folders merge, replacing files. Check: `Larp\bin\playset.env` exists, and there's no `Larp\Larp`.

What the playset adds to LarpCity's `Larp\` folder:

| File | What it is |
|---|---|
| `bin\larp.exe` | The playset's build of larp. |
| `bin\launch.ps1` | LarpCity's launcher plus one step: it reads `bin\playset.env` before your `user.env`. |
| `bin\playset.env` | The playset's default switches ([section 4](#4-whats-in-it-in-detail)). |
| `bin\playset-settings.ini`, `bin\playset-menu_style.ini` | The playset's starting F10 settings, copied into `data\7952987A\` on a new install only ([section 6](#6-starting-f10-settings)). |
| `bin\shader-replace\` | The replacement shaders built with this `larp.exe`. |
| `bin\fsr\amd_fidelityfx_denoiser_dx12.dll` | AMD's denoiser (FidelityFX SDK 2.4.0, AMD-signed, the same SDK as LarpCity's other FSR files), for Ray Regeneration (`LARP_FSR_RR`, off in the playset since v1.0.4). |
| `PLAYSET-BUILD.txt` | Version, base LarpCity version, source commit and the SHA-256 of `larp.exe`. |
| `PLAYSET-LICENSE.txt` | GPL-3.0. |

Your saves, `data\`, `cache\`, `options.ini`, `user.env` and `user.ps1` are never in the zip, so it never
overwrites them.

**Check a download:** the release notes list the SHA-256 of the zip and of `larp.exe`. In PowerShell:
`Get-FileHash .\jords-playset-v1.0.1-windows-amd-FULL.zip -Algorithm SHA256`.

---

## 3. Update

- **New playset release on the same LarpCity version:** extract the new playset zip over `Larp\`, as in step 2.
- **New playset release on a newer LarpCity version:** first extract LarpCity's **UPDATE** zip of that
  version over `Larp\` (or set up its FULL zip in a new folder and copy `cache\`, `data\` and
  `game-dir.txt` across), then the playset zip.
- **Back to plain LarpCity:** extract LarpCity's UPDATE zip of your version over `Larp\`. It replaces
  `larp.exe` and `launch.ps1`. Delete `bin\playset.env`.

The release notes say whether the shaders compile again after the update (`Shader cache: NONE / PARTIAL /
FULL`, as LarpCity labels its releases).

---

## 4. What's in it, in detail

### HUD-less FSR frame generation (own)

**Problem:** with frame generation on, the phone, HUD text and the little icons in the world looked grainy
or smeared, mostly while moving or scrolling. Frame generation needs the frame **without** the HUD, so it
can build the in-between frames from the scene alone and put the HUD back on top. In this game the last pass
grades (colour-corrects) one picture that the HUD has *already* been drawn into, so larp's HUD capture never
found the moment to copy the picture. Frame generation got no HUD-less frame at all.

**Fix:** the playset copies that picture just before the first HUD draw goes into it. After the game's last
pass, it runs that same pass a second time on the copy, into a texture of its own. That gives a correctly
graded frame without the HUD, and AMD's frame generation gets it with every frame.

- **On by default** whenever frame generation is on. `LARP_FG_HUDLESS=0` switches it off (frame generation
  then works as in plain LarpCity).
- The log (`logs\play.log`) says `the colour without the interface is graded by the title's last pass (first time)`
  when it works.
- Cost: one extra full-screen pass and three picture copies a frame. Hardly measurable.
- The HUD in generated frames is the HUD of the newest real frame. So scrolling text moves at the game's own
  frame rate, not the generated one. That's how AMD's frame generation handles a HUD; it no longer smears.

### Minimap zoom (own)

Two rows in **F10 → HUD → Minimap**:

| Row | What it does | Choices |
|---|---|---|
| **Minimap zoom** | How far the normal minimap shows | the game's own, 0.75x, 0.9x, 1.1x, 1.25x, 1.5x, 1.75x, 2x, 2.5x, 3x |
| **Minimap zoom, expanded** | How far the expanded minimap shows (after pressing the expand button) | the same |

Higher = more zoomed **out** (more of the map). For a minimap like the previous game's, try **1.25x** normal and
**2x** expanded. It applies straight away and is saved in `data\7952987A\settings.ini`. Build 1.0.2.1 only. On
another build the rows do nothing and the log says so.

### Map cursor (own)

- When the world map closes, the mouse is captured again at once. Before, the cursor stayed on screen until
  you moved the mouse.
- On the map, a controller press hands the map cursor back to the game, until the mouse moves again. Mission
  markers centre the map where they should, not where the mouse was.

### Overlay counts AMD's generated frames (own)

With `LARP_FSR_FG_PROXY=1`, AMD's swap chain makes the generated frames, so larp didn't see them and the
performance overlay showed the base frame rate. The overlay now counts them.

### Driving camera with a mouse (own)

- The vehicle camera's `auto` and `off` modes (`F8` cycles auto, off, on) hold the camera only while the mouse was
  the last to look around. Before, they also held it while you drove with a controller, so the camera looked
  stuck facing forward or sideways.
- Moving a pad's right stick gives the camera back to the game's own auto-centre, in every mode.
- A small mouse dead zone: single counts of sensor noise or a bumped desk no longer count as looking.

### FSR 4 frame generation on AMD's swap chain (SousaTrashBin)

`LARP_FSR_FG_PROXY=1`, `LARP_FSR_FG_VERSION=4.0.2`, `LARP_ANTILAG2_FG=1`

AMD's own frame-generation swap chain presents and paces the generated frames (smoother than larp's own
presenter on Radeon). It uses FSR 4 frame generation where the driver offers it and FSR 3.1 otherwise. Anti-Lag 2
is told which frames are generated. Needs **F10 → Frames → Frame generator: FSR** and frame generation on.

### Tree outline fix (bobjoe400)

`LARP_KILLS_GO_ON=all`

On AMD, trees and foliage against the sky had dark outlines. This shader translation keeps the neighbouring
pixels running where the original discards them, which removes the outlines. It's part of the shader cache:
switching it compiles the shaders again.

### Sharper textures: mip bias (egemego) and anisotropic filtering (larp-winner)

`LARP_MIP_BIAS=auto-soft`, `LARP_ANISOTROPY=16`

- **Mip bias:** with FSR upscaling, the game picks textures for the lower render size. `auto-soft` shifts them
  toward the display size, so textures are sharper without shimmering. `auto` is the full, sharper shift.
  A number sets a fixed offset (negative = sharper).
- **Anisotropic filtering:** the console build filters at 2x to 8x. The playset raises every anisotropic
  sampler to at least 16x, so roads and ground at flat angles stay sharp. The first start after changing it
  re-makes the affected pipelines once.

### AMD driver crash workarounds (Jaxe)

`LARP_AMD_LEAVE_OUT` (on for AMD cards by default, in larp itself)

Three draws make AMD's driver lose the device (crash with `-2005270523`). They're left out on AMD cards. The
log lists them. `LARP_AMD_LEAVE_OUT=off` draws them again, for testing a new driver.

### Recording order (harp) and async compute (off in the playset)

`LARP_RECORD_ORDER` (on in larp itself), `LARP_ASYNC_COMPUTE=0` (the playset)

Larp's recording threads take each frame's longest tasks first, so one long task no longer finishes last.
harp's port keeps the game's async compute working with larp's extra recording threads, but on AMD the game's
compute work runs faster on the graphics queue: in normal play on my RX 9070 XT the GPU wait per frame went from
about 4.8 ms to 0.4 ms, and frames over 100 ms went from about 13% to 3%. SousaTrashBin and Port Gellhorn found
the same. So the playset turns it off. `LARP_ASYNC_COMPUTE=` (empty) in `user.env` turns it back on. It doesn't
touch the shader cache.

### GPU speedups (v1.0.3)

Less work for the card each frame, from several forks. Those marked *shader cache* change how shaders are
translated: switching one off or on rebuilds the shaders at the next start (slow, once).

| What | From | Switch |
|---|---|---|
| **Native 16-bit math:** the game's half-precision sums, products and conversions run as halves on cards that report native 16-bit support (RDNA cards do), instead of through 32-bit floats. *Shader cache.* | Port Gellhorn (luannzin) | `LARP_NATIVE_F16=1`; `=narrow` only the conversions; empty: off |
| **Wave32 mesh shaders:** mesh shaders written for the console's 32-wide waves are declared as such; RDNA 4 otherwise runs them 64 wide. *Shader cache.* | SousaTrashBin | `LARP_MESH_WAVE32=1`; empty: off |
| **Shared reads:** in compute shaders, a read that is the same for every lane is made once per wave and kept in scalar registers, as on the console. *Shader cache.* | SousaTrashBin (after cool_fox) | `LARP_UNIFORM_LOADS=1`; empty: off |
| **Cheaper translation:** an exact float split instead of integer divides (#5515), memory fences only at barriers that need them (#5513), native bit-field reads, cheaper bit tests and 24-bit multiplies (#5516, #5519), one shared-memory atomic per wave (#3908). | larp upstream, via SousaTrashBin | always |
| **Shadow cascades:** a structured, optimised build of the tiled shadow cascades compute shader (41 KB instead of 173 KB). | jstBRA (larpcity #5603) | always |
| **VODKA's compute shaders:** hand-written replacements for eight of the game's compute shaders (GI probe sampling and accumulation, material masks, cloud density, raster classification, a radix sort, a fluid step; its volumetric fog march is left out, it caused ghosting on indoor fog). | VODKA (skuza) | always |
| **Barriers:** redundant global barriers merged per call (eyyun); a depth texture's twin only takes part in the layouts it is used in (VODKA). | eyyun, VODKA | always |
| **Root descriptors:** read-only layer descriptors are marked static, so the driver can cache them (#5497). | Vezlin1 | always |
| **Whole geometry buffers:** on cards with 14 GB or more, streamed geometry is made whole in card memory instead of tile-mapped piece by piece (#5499). | Vezlin1 | `LARP_GEOMETRY_WHOLE=0` keeps the tile mapping |
| **AMD compiler crash:** one compute shader that AMD's compiler crashed on in VODKA's optimised form (at every start, or a hang and a lost device later) is built without the optimiser. | own | always |

### Input and audio (LarpCity switches the playset turns on)

| Switch | Playset | What |
|---|---|---|
| `LARP_MOUSE_CAMERA` | `direct` | The mouse turns the camera 1:1, without the stick's dead zone and smoothing. |
| `LARP_KEYBOARD_DRIVING` | `1` | Drive with W/S/A/D, Space for the handbrake. |
| `LARP_DS_TOUCHPAD` | `map` | PlayStation touchpad: drag and pinch on the world map only. No d-pad swipes while playing, which a thumb triggers too easily. Pressing it still opens the map. `auto` brings the swipes back. |
| `LARP_AUDIO_LOCK` | `1` | The audio heap stays in RAM: no crackle after long sessions. |
| `LARP_XMA_PRIORITY` | `2` | The audio decoder runs above the GPU helper threads: no audio stutter on 8-core CPUs. |

### FSR Ray Regeneration (SousaTrashBin), off

`LARP_FSR_RR=1` in `user.env` turns it on. AMD's denoiser on the game's reflections, in place of the game's own filter. With
SousaTrashBin's newer fixes it gets every ray's hit distance, exact masks, the right depth sign and camera jitter,
and its result is kept past the game's own reflection smoothing (`LARP_FSR_RR_BYPASS_TR`, on). That took away the
heavy ghosting of v1.0.0-v1.0.2, and v1.0.3 had it on. It's off again since v1.0.4: bright flashes on props and car
bumpers when a scene comes into view, reflections that lag behind, and about 9 fps on an RX 9070 XT.
`LARP_FSR_RR_SHARP=1` tries a sharper tuning. The denoiser DLL is in `bin\fsr\`.

Every switch is also in the full [switch reference](environment-variables.md), marked *Jord's Playset*
where the playset sets it.

---

## 5. Changing the defaults

Don't edit `bin\playset.env`: every playset update replaces it. Put your changes in **`user.env`** beside
`options.ini` (copy `user.example.env` to `user.env`). It's read after the playset's file, so it wins.

```ini
# user.env examples
LARP_ANISOTROPY=8          # 8x instead of 16x
LARP_MIP_BIAS=auto         # sharper textures than auto-soft
LARP_FG_HUDLESS=0          # switch the HUD-less frame generation off
LARP_FSR_FG_PROXY=         # nothing after = = the playset default is switched off: larp presents frame generation itself
LARP_FSR_RR=1               # Ray Regeneration on
```

Settings that have an F10 row (resolution, upscaler, frame generation, HDR, controls, minimap zoom) are best set
in F10: a switch for them locks the F10 row.

---

## 6. Starting F10 settings

A new install starts with the settings I play with. On the first start, when there's no
`data\7952987A\settings.ini` yet, the launcher copies `bin\playset-settings.ini` and
`bin\playset-menu_style.ini` there. The console window says `playset starting settings: ...`.

- **An existing install keeps its own settings.** If `settings.ini` is already there, nothing is copied or
  changed, ever, also after an update.
- **Everything stays changeable in F10.** These are starting values, not locked switches. F10 writes every
  change to `settings.ini` as usual.
- **To start over** with the playset's settings, delete (or rename) `data\7952987A\settings.ini` and
  `menu_style.ini` and start the game. Your saves are in `data\7952987A\saves\` and aren't touched.

| F10 | Starting value | Why |
|---|---|---|
| Picture → Upscaler | FSR | FSR 4 on RDNA 4, FSR 3.1 otherwise: sharper than the game's own two-thirds upscale. |
| Picture → Upscaler mode | Ultra quality (0.77) | Close to native sharpness for a small cost. Quality (0.667) for more frames. |
| Picture → Upscaler sharpening | 0.6 | Takes back most of the softness FSR leaves on distant trees. Lower it if edges get halos. |
| Picture → Frame-rate cap | 60 | The game's own frame rate. Frame generation doubles what you see. |
| Frames → Frame generator | FSR | AMD's frame generation, through AMD's swap chain (`LARP_FSR_FG_PROXY=1`). |
| Frames → Frame generation | 2x | One generated frame per real frame. |
| Anti-Lag 2 | on | Less input delay with frame generation. |
| Vignette | off | No darkened screen corners. |
| HUD → Minimap zoom | 3x | The minimap shows much more of the map around you, so you see turns and areas coming. |
| HUD → Minimap zoom, expanded | 3x | The same for the zoomed-out minimap (D-pad Down). |
| Textures → Texture distance, distant | 4 | Sharper textures on distant models. 8 is sharper still, but costs the most card memory. |
| Textures → Texture upgrades a frame | 20 | Sharp textures arrive sooner, less pop-in. I play with 40 on 16 GB; 20 is safer for 8 GB cards. |
| Textures → Texture level bias | -0.5 | Finer texture levels farther out: distant leaves stay leaves. If distant foliage shimmers, set it to 0. |
| Display mode | borderless | Alt-tab without a mode switch. |
| DualSense triggers | on | Adaptive triggers on a DualSense (USB or Bluetooth). |
| Menu style | new | The new-look F10 menu, the one with the Controls tab (button icons, controller and mouse rows). The classic text panel is one row away: Menu style, at the end of its first page. |

**Not in the starting settings, set these yourself:**

- **Resolution:** set it to your screen's in F10 (I play at 2560x1440). It applies at the next start.
- **HDR:** only if your screen does HDR: `LARP_HDR=1` in `user.env`.
- **Button prompts:** Auto, so they follow what you touched last: key caps after the keyboard or mouse, PlayStation
  symbols after a DualSense. To pin one style: F10 → Controls → Controller → Button icons.
- **Object detail distance and Tree quality** (F10 → Textures, Quality) stay at the game's own values. They push
  the line where high detail starts farther out, but on my PC 1.5 and ultra took about a third of the fps
  (33 down to 21-27).
- **Other graphics quality options** (shadows, reflections and so on) stay at the game's own console values. On
  16 GB cards, don't set them all to the highest at once: the card runs out of memory (about 16.5 GB wanted
  against a 14 GB budget) and the game crashes.

Because the playset brings its own starting settings, LarpCity's "recommended settings for this PC" prompt
(which only appears on a fresh `settings.ini`) doesn't appear on a playset install.

---

## 7. Troubleshooting

LarpCity's [troubleshooting guide](troubleshooting-and-crashes.md) covers exit codes and crashes. Playset-specific:

| Symptom | Try |
|---|---|
| HUD flickers, looks doubled, or colours are off around it in generated frames | `LARP_FG_HUDLESS=0` in `user.env`. Please report it ([section 9](#9-reporting-a-problem)). |
| Frame generation does nothing | F10 → Frames: generator **FSR** and 2x. The log should say AMD's swap chain is in use. If your driver refuses FSR 4, `LARP_FSR_FG_VERSION=3.1`. |
| Uneven pacing with frame generation | Try without AMD's swap chain: `LARP_FSR_FG_PROXY=` and `LARP_ANTILAG2_FG=` (both empty) in `user.env`. |
| Device removed (`-2005270523`) on AMD | Check that the log lists `AMD driver crash workarounds`. A newer driver may have new programs; report it with the log. |
| Shimmering textures | `LARP_MIP_BIAS=` (empty) or a smaller number (`-0.5`). |
| Reflections flash, lag or smear | If you turned Ray Regeneration on (`LARP_FSR_RR=1` in `user.env`), take that line out. |
| Effects missing or broken after updating to v1.0.3 | Turn the new shader switches off one at a time in `user.env`: `LARP_NATIVE_F16=`, `LARP_MESH_WAVE32=`, `LARP_UNIFORM_LOADS=` (then `LARP_SHADER_OPT=`). Each change rebuilds the shaders once. Please report which one it was. |
| Lower fps or long frames after updating | `LARP_ASYNC_COMPUTE=` (empty) brings async compute back, in case your card does better with it. |
| Minimap zoom rows do nothing | Only build 1.0.2.1 is supported. The log says `minimap: zoom hook installed` on a supported build. |
| The game compiles shaders at every start | Something deletes `cache\`, often antivirus. See LarpCity's `2b-Optional-Defender-Exclusion-RunAsAdmin.bat`. |

---

## 8. Known issues

- **Phone scrolling with frame generation** looks less grainy with the HUD-less fix, but scrolling text still
  moves at the game's real frame rate. AMD's frame generation takes the HUD from the newest real frame. A next
  step (handing AMD the HUD layer itself) is being looked at.
- **Ray Regeneration** (off; `LARP_FSR_RR=1` turns it on): bright flashes on props when a scene comes into view, and
  reflections that lag behind.
- **The area-name popups** show only the first time you enter an area, as in the game itself. Showing them
  every time is being looked at.

---

## 9. Reporting a problem

Open an [issue](https://github.com/larperjord/jord-playset/issues) with:

- the playset version (`PLAYSET-BUILD.txt`) and your card, driver and Windows version;
- what you did and what happened;
- `logs\play.log` from that session (it's written fresh at each start, so copy it before starting again);
- your `user.env`, if you have one.

Please don't report playset problems to LarpCity: check first whether plain LarpCity has the same problem.

---

## 10. What the playset never contains

- No game files, code, assets or keys. You need your own copy of the game.
- Nothing that unlocks paid content.
- No downloader, telemetry or network use beyond what LarpCity itself does.
- No changes to your saves.
