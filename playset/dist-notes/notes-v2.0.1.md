**Base: VODKA [v0.8.1](https://github.com/skuza-oss/vodka/releases/tag/v0.8.1)** (by skuza, commit `da4549a`)

**2.0.1 adds a key to free video memory, third person in vehicles with first person on foot, and the rain fix
on by default.** The defaults are still my own play settings, for an RX 9070 XT (16 GB) at 2560x1440. On other
hardware, change the rows the README lists under "Change the defaults".

## What's new
- **F12 frees video memory.** Each press has the layer give back what it can of the card's memory for about
  12 seconds (spare heaps, copy slabs, kept mip levels, frame generation's idle copies). It freed 540 to 615 MB
  each time I measured.
- **Memory the system moved off the card is counted.** When the card goes past its budget, memory Windows moves
  from the card to the PC's memory is now counted as the card's own, so the layer trims instead of filling room
  that only seems free. On by default; `LARP_DEMOTION_PRESSURE=0` in `user.env` turns it off.
- **Frame generation lets go of old copies.** After an upscaler mode change, frame generation's idle copies of
  the old render size are released instead of being kept for the rest of the session (about 44 MB a pair at
  1440p).
- **First person on foot, third person in vehicles.** VODKA's first-person view (F7) can now hand over to the
  game's own third-person camera in any vehicle seat and come back on foot: F10, Camera, "First-person view in
  vehicles" (shown while first person is on; needs mouse and keyboard support, on by default), or
  `LARP_FIRST_PERSON_VEHICLES`. The starting settings have first person off, third person in vehicles and a
  field of view of 94.
- **Cutscenes keep the game's own view** while first person is on: the view is handed back while another
  camera films and taken again once gameplay is back. Checked in an unattended run only (handed back when another
  camera took over, taken again in gameplay); I haven't watched a real cutscene with it yet.
- **The rain fix is on by default.** This is VODKA's own rain fix (by kGierek, Enlil and KetcappDev, as its
  source file says); the playset only switches it on in the starting settings. Missions and cutscenes keep their
  own rain.
- **Siren light strength (experimental, no effect yet).** `LARP_SIREN_LIGHTS=2` in the defaults is meant to make
  emergency-vehicle siren lights twice as strong (their glare by less). The game's siren settings haven't been
  found in memory yet, so it changes nothing so far and only logs `siren lights:` lines (this build also
  records, read only, whether the game builds siren settings records at all; on my PC it builds none). It writes to the game's
  memory only after the data passes its checks. `LARP_SIREN_LIGHTS=` in `user.env` switches it and its probe
  off; without the variable the code does nothing at all.
- `LARP_FIRST_PERSON_TRACE=1` (off unless you set it) logs each first-person camera decision, for reporting a
  scene that shows the wrong view.

## Known problems
Seen on 2026-12-21 on my RX 9070 XT at 1440p native with frame generation:
- **Half the frame rate after the renderer is remade.** After the game remakes its renderer during a session
  (changing the upscaler mode, switching motion blur, or any F10 row that says the title makes its renderer's
  resources again), the frame rate can drop to about half (about 20 fps from about 40) and stay there. A restart
  clears it. Changing those rows only before a session, or restarting after changing them, avoids it.
- **F12 doesn't fix that.** It frees video memory and helped once when the card had just gone past its budget,
  but it didn't bring the frame rate back in the halved state. So the cause isn't settled and may not be memory.
- **Video memory still builds up** over a session (upstream
  [VODKA issue #4053](https://github.com/skuza-oss/vodka/issues/4053)). The card budget and copy slab rows in
  the defaults delay it.
- One AMD driver hang was seen on 2026-12-20.
- The night window flicker fix ([VODKA PR #4360](https://github.com/skuza-oss/vodka/pull/4360), by BUZZARDGTA)
  is active in the log but I haven't checked it at night yet.
- The siren light switch is experimental and does nothing yet.
- First person: locked dialogue scenes that aren't real cutscenes still show first person. Being worked on.

## Install
Same as 2.0.0: a complete portable folder; you don't need VODKA's own zip.
1. Extract **`jords-playset-v2.0.1-windows-amd.zip`** (Unblock it in Properties first) to a folder outside
   the game's folder.
2. In that folder, get the runtimes: `powershell -ExecutionPolicy Bypass -File scripts\get-runtimes.ps1 -Components D3D12,FSR`
   (VODKA's downloader: Direct3D 12 Agility SDK and AMD FidelityFX, checked by hash).
3. Run `configure.cmd`, pick your unpacked game folder, then start `play.cmd`.

**Upgrading from 2.0.0:** extract the zip over your 2.0.0 install, so its `JordsPlayset` folder lands on yours
(`cache\`, `data\`, `user.env` and `bindings.ini` aren't in the zip and stay), or copy those into a new folder.
Your own `settings.ini` and `bindings.ini` are kept: the new starting settings only apply to new installs, so set
the rain fix and "First-person view in vehicles" in F10 yourself if you want them. The shader cache is kept: none
of the changes touches the shader translator, the replacement shaders or a switch that shaders or pipelines depend
on. The first start may take a little longer than usual while the warm-start list, which belongs to each
`vodka.exe`, is made again.

Needs a processor with AVX2 (x86-64-v3), as VODKA's own builds do.

## SHA-256
    906F1EB892B17C936C4A09572F004DF0A67BAF06313B8502450C155ECFDCA9E1  jords-playset-v2.0.1-windows-amd.zip
    E8B8AEEA3D499885883CD1D3DF48C66E5DCC3B6316FF3DD2BEFEA69CC9D87B31  vodka.exe (inside the zip)
