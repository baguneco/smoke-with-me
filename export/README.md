# GLB export (branch `test`)

This directory is an asset export of the wallpaper, produced from the committed
`dist` pages. All `.glb` files are glTF 2.0 binary containers. They contain
meshes and image data and do not require JavaScript to load.

## Files

- `glb/scene.glb` — the environment and loose props: 674 triangle meshes,
  seven point sets, 49 sprites represented as textured quads, and the sampled
  `Street_42s` transform clip for traffic. All source visibility variants are
  included. Node `extras.sourceVisible` records the source's initial visibility.
  The file is an asset library; a player must use that metadata and choose
  which seasonal pieces to show. Node `extras.sourceRole` identifies sky,
  snowbanks, apartment panes, road reflections, cross lights and ambulance
  lamps or glows. The 530 apartment quads have warm colors in `COLOR_0` and
  matching `extras.windowStates` entries (0 off, 1 lit, 2 extra). Node extras
  also preserve additive blending, render order and unlit surfaces where needed.
  The phone's rail shadow has `sourceRole=phoneShade`, so the native player can
  hide it during pickup.
  `_INKMODE` selects the custom shader branch. The sky's cloud texture is embedded.
- `glb/character-0.glb` through `character-5.glb` — the six characters as
  skinned meshes with embedded textures and `Idle` and `Hello` clips. Extra
  face images for blinking and expressions are embedded for native playback,
  along with a 5 × 3 grid of directed eye textures for cursor tracking.
  These are produced by the source model editor's GLB exporter.
- `glb/character-N-casual.glb`, `-winter.glb`, `-summer.glb` — skinned outfit
  variants with the same named joints and bind pose as `character-N.glb`.
  The native player transfers the active `Idle`/`Hello` pose to the selected
  variant. Character 5 keeps the painted detail atlas from `assets/paint.json`
  and the matching detail UVs on the painted surfaces. Winter coat layers keep
  their fabric UVs and vertex colors. The face has a separate expression texture.
  Each outfit has a posed `extras.sourceRole=tail` mesh with 16 six-sided rings.
  UV seams can expand the 96 shared vertices to 540 triangle corners.
- `glb/manifest.json` — counts and the scene clip name.
- `glb/cigarette.glb` — the source cigarette mesh, exported separately so the
  native player can attach it to the animated hand. The lit tip carries
  `sourceRole=cigaretteTip` so the player can hide it during extraction.
- `glb/scene.glb` includes the cigarette pack and its lid, marked with
  `sourceRole=pack` and `sourceRole=packLid` for independent motion.
- `glb/vape.glb` — the eight parts of character 2's electronic cigarette,
  including the LED marked with `sourceRole=vapeLed`.
- `glb/studio-mikan.glb` and `studio-maple.glb` — the two bundled characters
  from the neighboring `yunagi-studio` repository, each with its own skeleton
  and `Breeze` and `Hello` clips. They are separate from the wallpaper cast.

The numeric character IDs match `assets/characters/N.json` and the cast order
in `src/wallpaper/cast.js`.

## Runtime behavior that GLB cannot carry

This export contains every source mesh category, but it does not reproduce the
wallpaper by itself. The original renders with custom shaders and computes
many effects and actions at runtime. The GLBs use portable basic materials;
seasonal shading, shadows, screen effects, expression selection, gaze direction, hair motion,
cloth deformation, weather particles, smoke behavior, sprite billboarding,
phone UI, and action scheduling need implementation in the target application.
Point sets in `scene.glb` are snapshots of their seed geometry, not particle
simulation. The outfit variants have a skeleton but no independent clips; they
use the corresponding base character pose. The character GLBs include
only the two clips the source editor can bake reliably. Interactive and paired
actions are not finite, context-free clips that can be extracted completely
without defining a capture plan for each state and transition.

## Rebuild and validation

Install Node.js and Chromium, then from this directory run:

```sh
npm ci
npm run build
npm run build -- --scene-only  # optional, rebuild just scene.glb and manifest.json
npm run build:studio  # requires ../yunagi-studio beside this repository
npm run verify
```

Set `CHROMIUM_PATH` if Chromium is not on `PATH`. The exporter loads local HTML
in a headless browser, samples the source scene, and writes GLBs here. The
validator checks all 29 outputs when the two studio models are present. It also checks the scene roles, pane data, gaze textures and tail geometry. The original source and `dist` files are not
modified. Attribution and asset terms remain in the repository's `NOTICE.md`.
