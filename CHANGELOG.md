# Changelog

What changed in each Jord's Playset release. LarpCity's own changes are in its
[releases](https://github.com/larpcity/larp/releases).

## v1.0.4 (2026-12-17), on LarpCity v1.3.1

**Shader cache: kept.** Only one shader is compiled again.

**FSR Ray Regeneration is off now.** Playing with it on, I kept seeing bright flashes on props and car bumpers when
a scene came into view, and reflections that lagged behind. It also cost about 9 fps standing still (44 → 35 on my
RX 9070 XT at native 1440p). The game's own reflection filter does the job instead, as on the console.
`LARP_FSR_RR=1` in `user.env` turns it back on.

**Shadows from lamps and other local lights:** the full shadow pass worked out each tile in two halves and kept only
one of them, which can show as blocky shadows. Both halves count now. From
[VODKA](https://github.com/skuza-oss/vodka) PR #2460 by hodenbaer, via VIctory Bogdy v2.4.0 by ByBogdy.

**Starting settings** (a new install only; an existing one keeps its own, see
[the guide](docs/playset.md#6-starting-f10-settings)):
- F10 opens in the new-look menu, which has the Controls tab with the button icons row. On an existing install:
  F10 → Menu style (the last row of the first page) → new.
- Texture upgrades a frame 10 → 20: sharp textures arrive sooner after a teleport or at speed.

## v1.0.3 (2026-12-14), on LarpCity v1.3.1

**Shader cache: FULL.** The first start translates and compiles every shader again (slow, once): the new base and
the new shader switches all change the translation.

**New base: LarpCity v1.3.1**, the final v1.3.1 (AMD: `release/amd-v1.3.1`, commit `87f9017`; rc.4 and the fixes
after it). From LarpCity: keyboard, mouse and controller fixes, F10 options that apply at once (frame-rate cap,
object detail), configurable right-stick keyboard bindings, the FPS collapse on cards under 10 GB much reduced,
experimental F10 picture rows (film grain, lens flares, field of view) and many crash and shader fixes. Their
[release notes](https://github.com/larpcity/larp/releases/tag/v1.3.1) have the full list.

**Own:**
- Driving camera: the vehicle camera's `auto` and `off` modes hold the camera only while the mouse was the last to
  look around. A pad's right stick gives it back to the game's auto-centre, and a small mouse dead zone keeps
  sensor noise from counting as looking. (Before, the camera could stay stuck facing one way while driving with a
  controller.)
- One compute shader that AMD's compiler crashed on in VODKA's optimised form (at every start, or a hang and a lost
  device later) is now built without the optimiser.

**GPU speedups, from other forks** (details in [the guide](docs/playset.md#gpu-speedups-v103)):
- **Async compute off** in the playset (`LARP_ASYNC_COMPUTE=0`): on my RX 9070 XT the GPU wait per frame went from
  about 4.8 to 0.4 ms in normal play, with far fewer long frames (SousaTrashBin and Port Gellhorn found the same on
  AMD). `LARP_ASYNC_COMPUTE=` in `user.env` turns it back on.
- **Native 16-bit shader math** (`LARP_NATIVE_F16=1`, on): from [Port Gellhorn](https://github.com/luannzin/port-gellhorn)
  by luannzin.
- **Wave32 mesh shaders** (`LARP_MESH_WAVE32=1`, on) and **shared reads in compute shaders**
  (`LARP_UNIFORM_LOADS=1`, on): from [SousaTrashBin](https://github.com/SousaTrashBin/larp) (the second after cool_fox).
- Cheaper translated shaders, from larp upstream via SousaTrashBin: #5513, #5515, #5516, #5519, #3908.
- A structured, optimised tiled shadow cascades shader (41 KB instead of 173 KB): jstBRA, larpcity #5603.
- Hand-written replacements for eight of the game's compute shaders (GI probes, material masks, clouds and
  others): [VODKA](https://github.com/skuza-oss/vodka) by skuza. Its two volumetric fog march shaders are left out:
  they left ghosting on fog and mist indoors and cost about 5 fps.
- Fewer GPU barriers (eyyun; a depth texture's twin from VODKA), static read-only root descriptors (Vezlin1, #5497),
  and streamed geometry made whole in card memory on 14 GB+ cards (Vezlin1, #5499; `LARP_GEOMETRY_WHOLE=0` keeps
  the old tile mapping).

**FSR Ray Regeneration on by default** (`LARP_FSR_RR=1`), with SousaTrashBin's newer fixes: every ray's hit distance,
exact masks, the right depth sign and jitter, and the result kept past the game's own reflection smoothing. The
heavy ghosting of earlier releases is gone; reflections can look a little soft while the camera moves. It costs
some fps: `LARP_FSR_RR=` in `user.env` turns it off.

**Picture fixes, from other forks:**
- Clouds: the game's cloud volume textures are read in the console's thick 3D layout, so clouds are no longer
  broken or blocky (larpcity #4123, SousaTrashBin).
- Ray-traced shadows from local lights: no grainy columns or square blocks (larpcity #3958, VODKA 0.7 #468).
- Sun shadows: the cascade tile list is read with its real format, so no stepped or flickering 16x16 squares
  (larpcity c90812f2 and eab552ed, VODKA 0.7).
- Water at night: no bright blue outlines along docks and plants at the water's edge (SousaTrashBin).
- Smaller ray-tracing and texture fixes: the console sampler's second LOD bias, negative ray TMin, ray extents
  and cube texture level clamps (SousaTrashBin, larpcity).

**Own:** changing the upscaler or its quality mid-game no longer leaves the frame rate low for the rest of the
session (on my card 33 fps fell to 19 until a restart). The game remakes its render targets while the old ones
are still being released, and for those seconds the layer put the game's memory copies in the PC's memory. They
now go to the card. `LARP_PLACE_AT_RESET=0` keeps the old behaviour.

Each new switch can be turned off on its own in `user.env`; see [the guide](docs/playset.md#7-troubleshooting).

## v1.0.2 (2026-12-12), on LarpCity v1.3.1-amd-rc.3

Ported from [VODKA](https://github.com/skuza-oss/vodka) (skuza, GPL-3.0), which carried most of them from
larpcity and larp upstream. Only the parts that apply on AMD; VODKA itself is NVIDIA-only.

- Phone camera photos are no longer all black on AMD (VODKA 0.3.2): the picture is taken to a copy-source
  state for the copy the game reads it through.
- No more red/blue/purple outlines along water edges (larpcity #1816 by hasmangreg and ivorycrayon;
  `LARP_ALIAS_OVERLAP_LIMIT=0` turns it off).
- Fast mouse turns keep full motion vectors for FSR: the game's ~330°/s camera turn limit between frames is
  removed (SAS CNF launcher 1.4.2 by SASKOMANDO, larpcity #3362; `LARP_TURN_LIMIT=1` keeps the limit).
- Crash and correctness fixes from larp upstream: #5466, #5473, #5488, #5490, #5504, #5522 (stale fog and
  cloud patches in open sky), and larpcity #3531 (water patch culling shader).
- Makeup and other colour layers in mirrors and close-ups render right on AMD (larpcity #3260/#3261 by
  SousaTrashBin).
- DirectStorage requests keep their file open until they finish (larp #5461).
- New F10 Display rows **Depth of field** and **Heat haze** (both on by default; take effect on the next start;
  `LARP_DEPTH_OF_FIELD=0`, `LARP_HEAT_HAZE=0`). From VODKA, after Darner / TrustNo1 and VIda. The first start
  after updating recompiles the shaders once.
- CPU-side speedups from VODKA: fewer redundant buffer bindings, lock-free checks for already-made host copies,
  cheaper lookups in the mip, queue and descriptor code.
- VODKA's shader optimiser and fast-math, **on by default** in the playset (`LARP_SHADER_OPT=vodka` in
  `playset.env`; `LARP_SHADER_OPT=` in `user.env` turns it off). It gets its own shader-cache keys, so the first
  start with it builds every shader again. On an RX 9070 XT the first test
  went from about 31 to about 38 fps at the same spot, with the GPU wait per frame down from ~6 ms to ~2.4 ms.
  It is new on AMD: AMD's compiler failed on one optimised shader, which is left out safely. Its guards against
  red smoke and water-foam artefacts are included; VODKA's fast fract shortcut is not.
- Starting settings: imposter quality back to the game's own (the settings I play with). Only for new installs.

## v1.0.1 (2026-12-10), on LarpCity v1.3.1-amd-rc.3

- PlayStation touchpad: map pan and pinch only by default (`LARP_DS_TOUCHPAD=map`), no accidental d-pad swipes while playing. A press still opens the map.
- Starting settings: both minimap zooms at 3x (normal and expanded).
- Updated 2026-12-11, starting settings for sharper distance (new installs only; an existing `settings.ini` is
  never changed): upscaler sharpening 0.3 → 0.6, imposter quality ultra, texture distance (distant) 4, texture
  upgrades a frame 10, texture level bias -0.5. Object detail distance and tree quality stay at the game's own:
  raising them cost about a third of the fps.

## v1.0.0 (2026-12-10), on LarpCity v1.3.1-amd-rc.3

Shader cache: expect the shaders to compile again on the first start after switching from plain LarpCity
(10-30 minutes; the playset's shader translation differs, for the tree outline fix). After that, each playset
release says what it does to the cache.

First release.

**Own:**
- HUD-less FSR frame generation where the game's last pass grades a picture the HUD is already in: the HUD
  is no longer morphed into generated frames (phone, HUD text, world icons). `LARP_FG_HUDLESS=0` turns it off.
- Minimap zoom: two F10 rows (normal and expanded), 0.75x to 3x.
- Map cursor: the mouse is captured again as soon as the map closes; a controller press hands the map cursor
  back to the game.
- The performance overlay counts the frames AMD's swap chain generates.
- Starting F10 settings for new installs (an existing install keeps its own).
- `bin\playset.env`: the playset's default switches, read before your `user.env`.

**From other forks:**
- FSR 4 frame generation on AMD's frame-generation swap chain, Anti-Lag 2 frame-generation markers, FSR Ray
  Regeneration (off): SousaTrashBin.
- Tree outline fix on AMD: bobjoe400.
- FSR texture mip bias: egemego.
- 16x anisotropic filtering floor: larp-winner.
- AMD driver crash workarounds: Jaxe.
- Longest-first recording order and async compute with extra recording threads: harp.

**Known issues:** scrolling HUD text (phone) moves at the game's real frame rate under frame generation. Area
name popups show only on the first visit, as in the game. Both are being looked at.
