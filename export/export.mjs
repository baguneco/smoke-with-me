// Run from the repository root: node export/export.mjs
// Development tool only. The exported GLBs have no JavaScript dependency.
import { chromium } from 'playwright';
import { build } from 'esbuild';
import { mkdtemp, mkdir, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';

const root = resolve(import.meta.dirname, '..');
const out = resolve(root, 'export/glb');
const scratch = await mkdtemp(join(tmpdir(), 'smoke-glb-'));
await mkdir(out, { recursive: true });
await build({ entryPoints: [resolve(root, 'export/gltf-bridge.mjs')], bundle: true,
  format: 'iife', globalName: 'GltfBridge', outfile: join(scratch, 'bridge.js') });
const browserPath = process.env.CHROMIUM_PATH || execFileSync('which', ['chromium'], { encoding: 'utf8' }).trim();
const browser = await chromium.launch({ executablePath: browserPath,
  args: ['--enable-unsafe-swiftshader'] });
try {
  const page = await browser.newPage({ acceptDownloads: true });
  page.on('pageerror', e => console.error('Browser:', e.message));
  await page.addInitScript(() => { window.requestAnimationFrame = () => 0; });
  const open = name => page.goto(pathToFileURL(resolve(root, 'dist', name)).href);
  const saveDownload = async (trigger, name) => {
    const pending = page.waitForEvent('download', { timeout: 120000 });
    await trigger();
    const download = await pending;
    await download.saveAs(join(out, name));
    console.log(name);
  };

  await open('model-editor.html');
  for (let i = 0; i < 6; i++) {
    if (i) await page.goto(pathToFileURL(resolve(root, 'dist/model-editor.html')).href + '?c=' + i);
    await page.waitForFunction(i => document.querySelector('#castSelect')?.value === String(i), i);
    await saveDownload(() => page.locator('#glb').click(), `character-${i}.glb`);
  }

  await open('index.html');
  await page.waitForFunction(() => typeof guest !== 'undefined' && !!guest);
  await page.addScriptTag({ path: join(scratch, 'bridge.js') });
  const sceneDownload = page.waitForEvent('download', { timeout: 120000 });
  const report = await page.evaluate(async () => {
    for (let i = 0; i < 6; i++) prepareGuest(i);
    await Promise.all([...detailPaint.sheets.values()].map(s => s.ready).filter(Boolean));
    const T = GltfBridge.THREE;
    const target = new T.Scene();
    target.name = 'Smoke with Me';
    const excluded = new Set(guests.map(g => g.resident.root));
    let omitActors = true, skipHidden = false;
    const nodes = [], textureCache = new Map(), materialCache = new Map();
    const paintedMeshes = new Map();
    const note = { meshes: 0, groups: 0, triangles: 0, points: 0,
      spritesAsQuads: 0, otherSkipped: 0, animatedNodes: 0, clips: [] };
    let serial = 0;
    function texture(old) {
      if (!old?.image || !['CANVAS', 'IMG'].includes(old.image.tagName)) return null;
      if (textureCache.has(old)) return textureCache.get(old);
      const map = new T.Texture(old.image);
      map.needsUpdate = true;
      map.flipY = old.flipY;
      map.wrapS = old.wrapS === THREE.RepeatWrapping ? T.RepeatWrapping : T.ClampToEdgeWrapping;
      map.wrapT = old.wrapT === THREE.RepeatWrapping ? T.RepeatWrapping : T.ClampToEdgeWrapping;
      map.magFilter = T.NearestFilter;
      map.minFilter = T.LinearFilter;
      map.colorSpace = T.SRGBColorSpace;
      textureCache.set(old, map);
      return map;
    }
    function material(old, colors) {
      const key = old.uuid + ':' + colors;
      if (materialCache.has(key)) return materialCache.get(key);
      const source = old.uniforms?.tex?.value || old.map;
      const map = texture(source);
      const mat = new T.MeshBasicMaterial({ name: old.name || `material-${materialCache.size}`,
        map, color: old.isShaderMaterial ? 0xffffff : old.color?.getHex() ?? 0xffffff,
        vertexColors: colors, side: T.DoubleSide,
        transparent: !!old.transparent, opacity: old.opacity ?? 1 });
      materialCache.set(key, mat);
      return mat;
    }
    function geometry(old, points = false) {
      const geo = new T.BufferGeometry();
      for (const key of ['position', 'normal', 'uv']) {
        const attr = old.getAttribute(key);
        if (attr) geo.setAttribute(key, new T.BufferAttribute(attr.array.slice(), attr.itemSize, attr.normalized));
      }
      const ink = old.getAttribute('ink');
      if (ink) {
        const colors = new Float32Array(ink.count * 3);
        for (let i = 0; i < ink.count; i++) colors.set([ink.getX(i), ink.getY(i), ink.getZ(i)], i * 3);
        geo.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
      }
      if (old.index) geo.setIndex(new T.BufferAttribute(old.index.array.slice(), 1));
      for (const group of old.groups) geo.addGroup(group.start, group.count, group.materialIndex);
      if (!points && !geo.getAttribute('normal')) geo.computeVertexNormals();
      return geo;
    }
    function bakePaint(g) {
      const sheet = detailPaint.sheets.get(g.I);
      if (!sheet || !detailPaint.data[g.I]) return;
      const size = detailPaint.size, canvas = document.createElement('canvas');
      canvas.width = canvas.height = size;
      const ctx = canvas.getContext('2d');
      const image = ctx.createImageData(size, size), dst = image.data;
      const cache = new Map();
      for (const f of sheet.faces) {
        const attrs = f.o.geometry.attributes;
        const tex = f.o.material.uniforms.tex.value;
        const pic = tex.image;
        if (!cache.has(pic)) cache.set(pic,
          pic.getContext('2d').getImageData(0, 0, pic.width, pic.height).data);
        const src = cache.get(pic);
        const corners = [f.k, f.k + 1, f.k + 2].map(k => [
          attrs.uv.getX(k), attrs.uv.getY(k),
          attrs.ink.getX(k), attrs.ink.getY(k), attrs.ink.getZ(k)]);
        for (let y = 0; y < f.side; y++) for (let x = 0; x < f.side; x++) {
          let u = x / Math.max(1, f.side - 1), v = y / Math.max(1, f.side - 1);
          const sum = Math.max(1, u + v); u /= sum; v /= sum;
          const at = k => corners[0][k] * (1 - u - v) + corners[1][k] * u + corners[2][k] * v;
          const wrap = (n, w) => Math.min(w - 1, Math.max(0, Math.floor(((n % 1) + 1) % 1 * w)));
          const sx = wrap(at(0), pic.width), sy = wrap(tex.flipY ? 1 - at(1) : at(1), pic.height);
          const si = 4 * (sy * pic.width + sx), di = 4 * ((f.y + y) * size + f.x + x);
          const opacity = sheet.bytes[di + 3] / 255;
          for (let k = 0; k < 3; k++)
            dst[di + k] = src[si + k] * at(k + 2) * (1 - opacity) + sheet.bytes[di + k] * opacity;
          dst[di + 3] = 255;
        }
      }
      ctx.putImageData(image, 0, 0);
      const map = new T.CanvasTexture(canvas);
      map.flipY = false; map.colorSpace = T.SRGBColorSpace;
      map.magFilter = T.NearestFilter; map.minFilter = T.LinearFilter;
      for (const mesh of sheet.meshes) paintedMeshes.set(mesh, map);
    }
    function visit(source, parent) {
      if (omitActors && excluded.has(source)) return;
      if (skipHidden && !source.visible) return;
      let copy;
      if (source.isMesh) {
        if (!source.geometry?.getAttribute('position')) return;
        const geo = geometry(source.geometry), colors = !!geo.getAttribute('color');
        const painted = paintedMeshes.get(source);
        if (painted && source.geometry.getAttribute('detailUV')) {
          const uv = source.geometry.getAttribute('detailUV');
          geo.setAttribute('uv', new T.BufferAttribute(uv.array.slice(), 2));
          geo.deleteAttribute('color');
        }
        copy = new T.Mesh(geo, painted
          ? new T.MeshBasicMaterial({ map: painted, side: T.DoubleSide })
          : Array.isArray(source.material)
            ? source.material.map(m => material(m, colors)) : material(source.material, colors));
        note.meshes++;
        note.triangles += (geo.index?.count ?? geo.getAttribute('position').count) / 3;
      } else if (source.isPoints) {
        const geo = geometry(source.geometry, true);
        const map = texture(source.material.map || source.material.uniforms?.tex?.value);
        copy = new T.Points(geo, new T.PointsMaterial({
          color: source.material.color?.getHex() ?? 0xffffff,
          size: source.material.size ?? 0.02, map,
          transparent: !!source.material.transparent }));
        note.points++;
      } else if (source.isSprite) {
        // glTF has no camera-facing sprite primitive; retain its textured quad.
        copy = new T.Mesh(new T.PlaneGeometry(1, 1), material(source.material, false));
        note.spritesAsQuads++;
      }
      else if (source.isGroup || source.isObject3D) { copy = new T.Group(); note.groups++; }
      else { note.otherSkipped++; return; }
      copy.name = `n${String(serial++).padStart(4, '0')}_${(source.name || source.type).replace(/[^a-zA-Z0-9_-]/g, '_')}`;
      copy.userData.sourceVisible = source.visible;
      copy.userData.sourceName = source.name || '';
      copy.userData.sourceType = source.type;
      copy.position.fromArray(source.position.toArray());
      copy.quaternion.fromArray(source.quaternion.toArray());
      copy.scale.fromArray(source.scale.toArray());
      copy.visible = source.visible;
      parent.add(copy);
      nodes.push([source, copy]);
      for (const child of source.children) visit(child, copy);
    }
    for (const child of scene.children) visit(child, target);

    // Sample the finite street animation on the original object hierarchy.
    // Runtime shaders, particles and behavior driven by interaction remain code.
    const duration = 42, fps = 10, samples = Math.round(duration * fps);
    const times = Array.from({ length: samples + 1 }, (_, i) => i / fps);
    const values = nodes.map(() => ({ p: [], q: [], s: [] }));
    for (const t of times) {
      updateStreet(t);
      nodes.forEach(([source], i) => {
        values[i].p.push(...source.position.toArray());
        values[i].q.push(...source.quaternion.toArray());
        values[i].s.push(...source.scale.toArray());
      });
    }
    const tracks = [];
    nodes.forEach(([, copy], i) => {
      for (const [field, size, Type, path] of [
        ['p', 3, T.VectorKeyframeTrack, 'position'],
        ['q', 4, T.QuaternionKeyframeTrack, 'quaternion'],
        ['s', 3, T.VectorKeyframeTrack, 'scale']]) {
        const data = values[i][field];
        if (!data.some((v, k) => Math.abs(v - data[k % size]) > 1e-5)) continue;
        tracks.push(new Type(`${copy.name}.${path}`, times, data));
        note.animatedNodes++;
      }
    });
    updateStreet(0);
    const clips = tracks.length ? [new T.AnimationClip('Street_42s', duration, tracks)] : [];
    note.clips = clips.map(c => c.name);
    const bytes = await new GltfBridge.GLTFExporter().parseAsync(target,
      { binary: true, animations: clips, onlyVisible: false, trs: true, maxTextureSize: 2048 });
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([bytes], { type: 'model/gltf-binary' }));
    link.download = 'scene.glb';
    document.body.append(link); link.click(); link.remove();
    setTimeout(() => URL.revokeObjectURL(link.href), 5000);
    window.exportVariant = async (i, variant) => {
      const g = guests[i], root = g.resident.root, wasVisible = root.visible;
      const descriptor = Object.getOwnPropertyDescriptor(festival, 'occasion');
      const stage = new T.Scene();
      stage.name = `Character ${i} ${variant}`;
      try {
        if (i === 5 && !paintedMeshes.size) bakePaint(g);
        Object.defineProperty(festival, 'occasion', { configurable: true,
          get: () => variant === 'summer' ? 'summer' : '' });
        g.parka(variant === 'winter', 0, 0);
        root.visible = true;
        omitActors = false; skipHidden = true;
        visit(root, stage);
        const data = await new GltfBridge.GLTFExporter().parseAsync(stage,
          { binary: true, onlyVisible: true, trs: true, maxTextureSize: 2048 });
        const bytes = new Uint8Array(data);
        let binary = '';
        for (let k = 0; k < bytes.length; k += 0x8000)
          binary += String.fromCharCode(...bytes.subarray(k, k + 0x8000));
        return btoa(binary);
      } finally {
        Object.defineProperty(festival, 'occasion', descriptor);
        g.parka(false, 0, 0);
        root.visible = wasVisible;
        omitActors = true; skipHidden = false;
      }
    };
    return note;
  });
  await (await sceneDownload).saveAs(join(out, 'scene.glb'));
  for (let i = 0; i < 6; i++) {
    for (const variant of ['casual', 'winter', 'summer']) {
      const name = `character-${i}-${variant}.glb`;
      const base64 = await page.evaluate(([i, variant]) => window.exportVariant(i, variant),
        [i, variant]);
      await writeFile(join(out, name), Buffer.from(base64, 'base64'));
      console.log(name);
    }
  }
  await writeFile(join(out, 'manifest.json'), JSON.stringify(report, null, 2) + '\n');
  console.log(report);
} finally {
  await browser.close();
  await rm(scratch, { recursive: true, force: true });
}
