# Native GLB player

The Rust player uses winit and wgpu. It loads the GLBs directly and has no
browser, WebView, JavaScript or Godot runtime dependency.

From the repository root, run

```sh
cargo run --manifest-path native-rust/Cargo.toml --release
```

On NixOS the native shell supplies the toolchain and Wayland/Vulkan libraries.

```sh
nix develop .#native --command cargo run --manifest-path native-rust/Cargo.toml --release
```

The default asset root is the checkout containing the crate. An optional final
argument selects a different root containing `export/glb/`. The startup log
shows the GPU and backend. Keep the GLBs together with the player when moving it.

## Interaction

Click the phone on the railing or press `Tab` to open the native settings panel.
The two halves of a row step backwards and forwards. Click outside, click
Close or press `Esc` to dismiss the panel. Pass `--phone` to start with it open.

| Input | Action |
| --- | --- |
| Click the character or press `Space` | Play the Hello greeting |
| `1`–`6`, `O` | Choose a resident and cycle auto, casual, winter and summer outfits |
| `C` | Start a smoking cycle |
| `Z` | Cycle sleep off, on and automatic. Auto uses local midnight to 06:00, even with manual lighting |
| `N`, `D`, `T` | Toggle night or day against dusk, or follow the local clock |
| `W`, `S`, `A` | Cycle weather or season manually, or follow calendar weather |
| `L` | Cycle Original, Warm, Cool, Gold, Superia and Acros |
| `V` | Switch between the wide desktop crop and the classic view |
| `-`, `=`, arrow keys | Adjust zoom and framing |
| `P` | Pause or resume. An idle paused window waits for events |
| `Esc` | Exit when the phone is closed |

The settings file is `$XDG_CONFIG_HOME/smoke-with-me/native.json`, falling back
to `~/.config/smoke-with-me/native.json`. The current gesture, open panel and
pause state belong to the session. Pointer tracking fades when the pointer rests.
Clicks use the projected phone position and the posed triangles of the active outfit.

## Checking assets and rendering snapshots

Run `--check-assets [ROOT]` without a display or GPU to load all 27 player
assets, including every outfit. It checks the scene metadata, clips, face
images, bones and tail topology, and reports the failing file. The two
optional studio GLBs are checked separately by the export validator.

```sh
nix develop .#native --command cargo run --manifest-path native-rust/Cargo.toml --release -- --check-assets
```

Render a PNG on the GPU without creating a window. Arguments are the output path,
width, height, scene time in seconds (0–3600) and optional asset root.

```sh
nix develop .#native --command cargo run --manifest-path native-rust/Cargo.toml --release -- --snapshot /tmp/balcony.png 1920 1200 18.3
nix develop .#native --command cargo run --manifest-path native-rust/Cargo.toml --release -- --phone --snapshot /tmp/phone.png 1280 800 1
nix develop .#native --command cargo test --manifest-path native-rust/Cargo.toml --offline
node export/verify.mjs
```

Snapshots use the same render passes and saved settings as the window. For
comparisons use an isolated `XDG_CONFIG_HOME` and manual clock, weather and
sleep settings. The clock readout and quiet hours still use local time.
The snapshot advances the simulation at 30 Hz and samples the moving smoke
and breath emitters over the final two seconds. Random schedules use fixed seeds
in Rust. They can differ from a fresh JavaScript session.

## Port coverage

The player loads the scene, cigarette, electronic cigarette and six animated base characters.
It loads each skinned outfit on demand, transfers the current pose and updates
the procedural tail and finger curls. Native controllers handle idle gestures, eyelids and mouth
shapes, gaze, sleep, the rail contact, smoking, glow and exhaled particles.
The handset lifts into the character's right hand and returns to the rail on
close. The wrist follows its grip point and the head turns toward the screen.
The outfit hand mesh wraps around the phone and resets after release.
During pickup the fingertip vertices stay clear of the glass.
Smoking and phone pickup wait for the other action to release the right hand.
Smoking starts with the exported pack: the left hand takes it from the pocket,
opens the lid and holds it while the right hand extracts a cigarette. The pack
then returns to the pocket. Both hands follow the prop and the outfit fingers
wrap around it. The cigarette tip and tip smoke are hidden during extraction.
Residents 0 and 1 also support the two-handed chin rest and stretching gesture.
Each hand returns to its undeformed mesh before the next pose is applied.
Resident 5 can flick ash from the cigarette. Three small octahedra detach at
the source gesture times, fall independently and shrink away. The gesture
deck considers the last three actions and excludes incompatible gestures in rain.
Resident 2 holds the exported electronic cigarette, with a draw-responsive LED.
Its idle gestures include inspecting the device and lifting it to the mouth;
two smoke rings leave the moving face position after the draw.
The street controller owns all 13 channels represented by the exported
`Street_42s` preview, including traffic, train scheduling and ambulance lights.
The 530 windows use exported warmth and initial states, with timed fades and
occasional silhouettes in visible rooms.

WGSL handles lighting, PCF shadows, seasonal materials, wet road and railing
highlights, snow accumulation, particles and color grading. Painted atlas and
face texels are sampled in the source shader's color space. A separate pass
draws the phone controls at output resolution.

The native settings panel is a compact alternative to the original handset UI.
Object handoffs, the full gesture repertoire, paired
and holiday scenes, focus mode, audio and some visual refinements are pending.
See [the migration plan](../PLAN.md) for the remaining work.


The optional GPU regression test captures the chin rest, stretch, ash flick, held phone, electronic cigarette, smoke rings and pack action to the system
temporary directory. On NixOS, preserve the images outside the temporary shell.

```sh
nix develop .#native --command env TMPDIR=/tmp cargo test --manifest-path native-rust/Cargo.toml --offline gesture_snapshots -- --ignored --nocapture
```
