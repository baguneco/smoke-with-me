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
  which seasonal pieces to show.
- `glb/character-0.glb` through `character-5.glb` — the six characters as
  skinned meshes with embedded textures and `Idle` and `Hello` clips. These are
  produced by the source model editor's GLB exporter.
- `glb/character-N-casual.glb`, `-winter.glb`, `-summer.glb` — geometry snapshots
  of each outfit, including accessories attached to its character hierarchy.
  These variants are static. The character 5 snapshots include the painted
  detail atlas from `assets/paint.json`, baked into their textures.
- `glb/manifest.json` — counts and the scene clip name.
- `glb/studio-mikan.glb` and `studio-maple.glb` — the two bundled characters
  from the neighboring `yunagi-studio` repository, each with its own skeleton
  and `Breeze` and `Hello` clips. They are separate from the wallpaper cast.

The numeric character IDs match `assets/characters/N.json` and the cast order
in `src/wallpaper/cast.js`.

## Runtime behavior that GLB cannot carry

This export contains every source mesh category, but it does not reproduce the
wallpaper by itself. The original renders with custom shaders and computes
many effects and actions at runtime. The GLBs use portable basic materials;
seasonal shading, shadows, screen effects, face expressions, gaze, hair motion,
cloth deformation, weather particles, smoke behavior, sprite billboarding,
phone UI, and action scheduling need implementation in the target application.
Point sets in `scene.glb` are snapshots of their seed geometry, not particle
simulation. The outfit snapshots have no skeleton. The character GLBs include
only the two clips the source editor can bake reliably. Interactive and paired
actions are not finite, context-free clips that can be extracted completely
without defining a capture plan for each state and transition.

## Rebuild and validation

Install Node.js and Chromium, then from this directory run:

```sh
npm ci
npm run build
npm run build:studio  # requires ../yunagi-studio beside this repository
npm run verify
```

Set `CHROMIUM_PATH` if Chromium is not on `PATH`. The exporter loads local HTML
in a headless browser, samples the source scene, and writes GLBs here. The
validator checks all 27 outputs. The original source and `dist` files are not
modified. Attribution and asset terms remain in the repository's `NOTICE.md`.
