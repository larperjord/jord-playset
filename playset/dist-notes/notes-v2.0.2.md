**Base: VODKA [v0.8.1](https://github.com/skuza-oss/vodka/releases/tag/v0.8.1)** (by skuza, commit `da4549a`)

**2.0.2 is the build I'm playing now, with my current settings as the defaults**, for an RX 9070 XT (16 GB) at
2560x1440. I go for visual fidelity at a stable, playable frame rate: native resolution, no upscaling (FSR only does
the anti-aliasing), with 2x frame generation. On other hardware, change the rows the README lists under "Change the defaults".

**Any fps number of mine counts real, rendered frames only**, at native resolution with 2x frame generation on.
Generated frames are not counted, so about twice as many reach the screen. With frame generation off, the same scene
may run a few fps higher, because generating frames costs some GPU time.

## What's new
- **First person from the controller.** The DualSense's mute button switches first person, as F7 does.
- **First-person crosshair.** F10, Display, Camera: off, while aiming, or always.
- **Time of day.** F10, Graphics, Effects: moves the game's clock on to a chosen hour, once, when you change it in
  play. **If you save afterwards, the new time is saved too.**
- **Siren brightness and Siren reach.** F10, Graphics, Effects: 1x to 4x, live, for police light bars. This replaces
  2.0.1's siren switch, which did nothing. The new values reach the game's lights, but I could hardly see the
  difference in play so far and haven't measured it.
- **More room before the card is full.** The card budget goes from 13400 to 12800 MB, so the layer trims earlier.
  Distant textures may look softer at times.
- **Render targets stay on the card first.** They get a higher residency priority, so that Windows should move streamed
  textures first when the card is full. `LARP_RESIDENCY_TARGETS=0` in `user.env` turns it off.
- **Starting settings as I play now:** motion blur on, HDR brightness 55 and black level 55, performance alerts off,
  siren brightness and reach 4x.

The time of day, siren, crosshair and mute button additions are for game build 1.0.2.1; first person already was.

## Known problems
- **The frame rate can halve for the rest of a session.** I've seen it after F10 changes that remake the renderer
  (upscaler mode, motion blur), and once in the same second video memory passed the old 13400 MB budget. It stays
  after the memory is freed, and a restart clears it. The cause isn't proven. The two memory changes above are meant
  to make it rarer; I haven't played enough with them to say that they do.
- **Video memory still builds up** over a session (upstream
  [VODKA issue #4053](https://github.com/skuza-oss/vodka/issues/4053)).
- One AMD driver hang was seen on 2026-12-20.
- First person: locked dialogue scenes that aren't real cutscenes still show first person.

## Install
A complete portable folder; you don't need VODKA's own zip.
1. Extract **`jords-playset-v2.0.2-windows-amd.zip`** (Unblock it in Properties first) to a folder outside
   the game's folder.
2. In that folder, get the runtimes: `powershell -ExecutionPolicy Bypass -File scripts\get-runtimes.ps1 -Components D3D12,FSR`
   (VODKA's downloader: Direct3D 12 Agility SDK and AMD FidelityFX, checked by hash).
3. Run `configure.cmd`, pick your unpacked game folder, then start `play.cmd`.

**Upgrading from 2.0.x:** extract the zip over your install, so its `JordsPlayset` folder lands on yours (`cache\`,
`data\`, `user.env` and `bindings.ini` aren't in the zip and stay). Your own `settings.ini` is kept, so the new
starting settings only apply to new installs. The shader cache is kept.

Needs a processor with AVX2 (x86-64-v3), as VODKA's own builds do.

## SHA-256
    B4BD7E5E88257A452DD7DEC56EAEC6ABB1D4660FF5AA50B59C2253DD0EC68FE8  jords-playset-v2.0.2-windows-amd.zip
    38595788A6EE2D8D8AE293957E9433CB0C4D7ACEE90AF6E70E43069FDB64BBD4  vodka.exe (inside the zip)
