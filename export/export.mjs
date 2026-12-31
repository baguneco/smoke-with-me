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
const sceneOnly = process.argv.includes('--scene-only');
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
  await page.addInitScript(() => {
    window.requestAnimationFrame = () => 0;
    // Keep scheduled street traffic and its sampled animation reproducible.
    let randomState = 0x5eed1234;
    Math.random = () => (randomState = (Math.imul(randomState, 1664525) + 1013904223) >>> 0) / 4294967296;
  });
  const open = name => page.goto(pathToFileURL(resolve(root, 'dist', name)).href);
  const saveDownload = async (trigger, name) => {
    const pending = page.waitForEvent('download', { timeout: 120000 });
    await trigger();
    const download = await pending;
    await download.saveAs(join(out, name));
    console.log(name);
  };

  if (!sceneOnly) await open('model-editor.html');
  for (let i = 0; !sceneOnly && i < 6; i++) {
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
    function texture(old, additive = false) {
      if (!old?.image || !['CANVAS', 'IMG'].includes(old.image.tagName)) return null;
      const key = `${old.uuid}:${additive}`;
      if (textureCache.has(key)) return textureCache.get(key);
      let image = old.image;
      if (additive) {
        // glTF has alpha blending but no additive blend mode. Convert black
        // light-halo texels to transparency so the portable material has the
        // same silhouette instead of an opaque black rectangle.
        const canvas = document.createElement('canvas');
        canvas.width = image.width; canvas.height = image.height;
        const ctx = canvas.getContext('2d');
        ctx.drawImage(image, 0, 0);
        const data = ctx.getImageData(0, 0, canvas.width, canvas.height);
        for (let i = 0; i < data.data.length; i += 4) {
          const light = Math.max(data.data[i], data.data[i + 1], data.data[i + 2]);
          data.data[i + 3] = Math.round(data.data[i + 3] * light / 255);
          data.data[i] = data.data[i + 1] = data.data[i + 2] = 255;
        }
        ctx.putImageData(data, 0, 0);
        image = canvas;
      }
      const map = new T.Texture(image);
      map.needsUpdate = true;
      map.flipY = old.flipY;
      map.wrapS = old.wrapS === THREE.RepeatWrapping ? T.RepeatWrapping : T.ClampToEdgeWrapping;
      map.wrapT = old.wrapT === THREE.RepeatWrapping ? T.RepeatWrapping : T.ClampToEdgeWrapping;
      map.magFilter = T.NearestFilter;
      map.minFilter = T.LinearFilter;
      map.colorSpace = T.SRGBColorSpace;
      textureCache.set(key, map);
      return map;
    }
    function material(old, colors) {
      const key = old.uuid + ':' + colors;
      if (materialCache.has(key)) return materialCache.get(key);
      const source = old.uniforms?.tex?.value || old.map ||
        (old === sky.material ? textures.cloud : null);
      const additive = old.blending === T.AdditiveBlending;
      const map = texture(source, additive);
      const mat = new T.MeshBasicMaterial({ name: old.name || `material-${materialCache.size}`,
        map, color: old.isShaderMaterial ? 0xffffff : old.color?.getHex() ?? 0xffffff,
        vertexColors: colors, side: T.DoubleSide,
        transparent: !!old.transparent || additive, opacity: old.opacity ?? 1 });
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
      const warmth = old.getAttribute('warmth');
      if (warmth && old.getAttribute('room'))
        geo.setAttribute('color', new T.Float32BufferAttribute(warmth.array.slice(), 3));
      if (ink) {
        const colors = new Float32Array(ink.count * 3);
        const modes = new Float32Array(ink.count);
        for (let i = 0; i < ink.count; i++) colors.set([ink.getX(i), ink.getY(i), ink.getZ(i)], i * 3);
        for (let i = 0; i < ink.count; i++) modes[i] = ink.getW(i);
        geo.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
        geo.setAttribute('inkMode', new T.Float32BufferAttribute(modes, 1));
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
      // rig.swap(false) restores bind geometry without the atlas UVs that
      // detailPaint attached to the animated copy. Keep both together.
      for (const mesh of sheet.meshes) {
        const uv = mesh.geometry.getAttribute('detailUV');
        if (uv) paintedMeshes.set(mesh, { map, uv });
      }
    }
    function visit(source, parent) {
      if (omitActors && excluded.has(source)) return;
      if (skipHidden && !source.visible) return;
      let copy;
      if (source.isMesh) {
        if (!source.geometry?.getAttribute('position')) return;
        const geo = geometry(source.geometry), colors = !!geo.getAttribute('color');
        if (source === sky) geo.setAttribute('inkMode',
          new T.Float32BufferAttribute(new Float32Array(geo.getAttribute('position').count).fill(100), 1));
        const painted = paintedMeshes.get(source);
        if (painted) {
          const { uv } = painted;
          geo.setAttribute('uv', new T.BufferAttribute(uv.array.slice(), 2));
          geo.deleteAttribute('color');
        }
        copy = new T.Mesh(geo, painted
          ? new T.MeshBasicMaterial({ map: painted.map, side: T.DoubleSide })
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
      if (source.renderOrder) copy.userData.renderOrder = source.renderOrder;
      if (source.material?.isMeshBasicMaterial) copy.userData.unlit = true;
      if (source === sky) copy.userData.sourceRole = 'sky';
      if (source.geometry?.getAttribute('room')) {
        copy.userData.sourceRole = 'apartments';
        copy.userData.windowStates = litWindows.map(r => r.on ? 1 : r.extra ? 2 : 0);
      }
      if (source.material?.blending === THREE.AdditiveBlending) {
        copy.userData.additive = true;
        if (source.material.map === textures.roadGlint) {
          copy.userData.sourceRole = 'roadReflection';
          copy.userData.strength = source.parent === scene ? .72 :
            source.position.x === -source.parent.userData.nose ? .61 : .69;
        } else if (source.material.map === textures.crossLight) {
          copy.userData.sourceRole = 'crossLight';
          const room = litWindows.findIndex(r => r.position.x === source.position.x &&
            r.position.y === source.position.y && Math.abs(r.position.z + .012 - source.position.z) < 1e-5);
          if (room >= 0) copy.userData.room = room;
          else if (source.parent === scene || source.parent === train) copy.userData.large = true;
        } else if (source.parent === ambulance && source.position.y === .822) {
          copy.userData.sourceRole = 'beaconGlow';
        }
      }
      if (source.parent === ambulance && source.position.y === .81)
        copy.userData.sourceRole = 'beaconLamp';
      if (source.isSprite && glints.some(({ s }) => s === source))
        copy.userData.replacedGlow = true;
      if (source === snowbanks) copy.userData.sourceRole = 'snowbanks';
      if (source === phoneShade) copy.userData.sourceRole = 'phoneShade';
      if (source === pack) copy.userData.sourceRole = 'pack';
      if (source === lid) copy.userData.sourceRole = 'packLid';
      if (source === hers.obj.children[4]) copy.userData.sourceRole = 'cigaretteTip';
      if (source.parent?.name === 'ハメねこ · 电子烟' &&
          source === source.parent.children.at(-1)) copy.userData.sourceRole = 'vapeLed';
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
    function skinnedVariant(g, root) {
      const rig = g.rig, stage = new T.Scene();
      const bones = rig.ordered.map(source => {
        const bone = new T.Bone(); bone.name = source.name; return bone;
      });
      for (let i = 0; i < bones.length; i++) {
        const parentIndex = rig.ordered.indexOf(rig.ordered[i].parent);
        if (parentIndex >= 0) bones[parentIndex].add(bones[i]);
        const local = rig.bind[i].clone();
        if (parentIndex >= 0) local.premultiply(rig.bind[parentIndex].clone().invert());
        local.decompose(bones[i].position, bones[i].quaternion, bones[i].scale);
      }
      bones[0].scale.copy(root.scale);
      stage.add(bones[0]);
      const skeleton = new T.Skeleton(bones, rig.skeleton.boneInverses.map(m => m.clone()));
      root.updateMatrixWorld(true);
      const jointNames = new Map(Object.entries(g.resident.joints).map(([name, object]) => [object, name]));
      jointNames.set(root, 'Root');
      const local = new T.Vector3(), transform = new T.Matrix4(), normalMatrix = new T.Matrix3();
      root.traverse(source => {
        if (!source.isMesh || !source.geometry?.getAttribute('position')) return;
        for (let parent = source; parent; parent = parent.parent) {
          if (!parent.visible) return;
          if (parent === root) break;
        }
        let joint = source;
        while (joint && !jointNames.has(joint)) joint = joint.parent;
        if (!joint) return;
        const name = jointNames.get(joint);
        const bind = rig.bind[rig.ids[name] ?? 0];
        transform.copy(joint.matrixWorld).invert().multiply(source.matrixWorld);
        normalMatrix.getNormalMatrix(bind.clone().multiply(transform));
        const geo = geometry(source.geometry), positions = geo.getAttribute('position');
        const normals = geo.getAttribute('normal');
        const joints = [], weights = [];
        for (let k = 0; k < positions.count; k++) {
          local.fromBufferAttribute(positions, k).applyMatrix4(transform);
          const [a, w, b = 0, f = 0] = rig.weights(name, local.x, local.y, local.z);
          joints.push(a, b, 0, 0); weights.push(w, f, 0, 0);
          local.applyMatrix4(bind).toArray(positions.array, k * 3);
          if (normals) local.fromBufferAttribute(normals, k)
            .applyMatrix3(normalMatrix).normalize().toArray(normals.array, k * 3);
        }
        geo.setAttribute('skinIndex', new T.Uint16BufferAttribute(joints, 4));
        geo.setAttribute('skinWeight', new T.Float32BufferAttribute(weights, 4));
        // Painting wraps source materials for character 5, so identify the
        // face by its original ink tag as well as by the material reference.
        const ink = source.geometry.getAttribute('ink');
        const isFace = source.material === g.materials.awake ||
          (ink && ink.count > 0 && Math.abs(ink.getW(0) + 4) < 0.001);
        const isLocks = source.material === g.materials.locks ||
          (ink && ink.count > 0 && Math.abs(ink.getW(0) + 3.25) < 0.001);
        // The paint atlas is laid out for the editable body surfaces. Baking
        // winter layers through it corrupts their original plain fabric UVs.
        let winterCloth = false;
        for (let parent = source.parent; parent && parent !== root; parent = parent.parent)
          if (parent.userData.winterCloth) winterCloth = true;
        const painted = isFace || winterCloth ? null : paintedMeshes.get(source);
        if (painted) {
          const { uv } = painted;
          if (uv.count !== positions.count) throw Error(`Invalid atlas UV count for ${name}`);
          geo.setAttribute('uv', new T.BufferAttribute(uv.array.slice(), 2));
          geo.deleteAttribute('color');
        }
        const colors = !!geo.getAttribute('color');
        const mat = painted
          ? new T.MeshBasicMaterial({map: painted.map, side: T.DoubleSide})
          : Array.isArray(source.material)
            ? source.material.map(m => material(m, colors)) : material(source.material, colors);
        if (!Array.isArray(mat) && isFace) mat.name = 'awake';
        if (!Array.isArray(mat) && isLocks) mat.name = 'locks';
        const mesh = new T.SkinnedMesh(geo, mat);
        if (name === 'tail') mesh.userData.sourceRole = 'tail';
        mesh.name = source.name || `Outfit mesh ${stage.children.length}`;
        mesh.bind(skeleton, new T.Matrix4());
        stage.add(mesh);
      });
      return stage;
    }
    window.exportVariant = async (i, variant) => {
      const g = guests[i], root = g.resident.root, wasVisible = root.visible;
      const descriptor = Object.getOwnPropertyDescriptor(festival, 'occasion');
      try {
        if (i === 5 && !paintedMeshes.size) bakePaint(g);
        Object.defineProperty(festival, 'occasion', { configurable: true,
          get: () => variant === 'summer' ? 'summer' : '' });
        g.parka(variant === 'winter', 0, 0);
        root.visible = true;
        // The procedural tail is a zero-filled tube until its first update.
        // Give standalone viewers a rest pose and retain the original topology.
        const restPosition = root.position.clone();
        root.position.set(-.34, 0, -4.979);
        try { g.tailPose(0, 0, 0, 0); }
        finally { root.position.copy(restPosition); }
        g.rig.swap(false);
        const stage = skinnedVariant(g, root);
        stage.name = `Character ${i} ${variant}`;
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
        g.rig.swap(true);
        root.visible = wasVisible;
      }
    };
    window.exportCigarette = async (vape = false) => {
      const stage = new T.Scene();
      stage.name = vape ? 'Vape' : 'Cigarette';
      const wasVisible = hers.obj.visible;
      const glow = hers.obj.children.find(child => child.isSprite);
      const glowVisible = glow?.visible;
      try {
        hamePod.equip(vape);
        hers.obj.visible = true;
        if (glow) glow.visible = false;
        skipHidden = true;
        visit(hers.obj, stage);
        const data = await new GltfBridge.GLTFExporter().parseAsync(stage,
          { binary: true, onlyVisible: true, trs: true });
        const bytes = new Uint8Array(data);
        let binary = '';
        for (let k = 0; k < bytes.length; k += 0x8000)
          binary += String.fromCharCode(...bytes.subarray(k, k + 0x8000));
        return btoa(binary);
      } finally {
        skipHidden = false;
        hers.obj.visible = wasVisible;
        if (glow) glow.visible = glowVisible;
        hamePod.equip(guest.I === 2);
      }
    };
    return note;
  });
  await (await sceneDownload).saveAs(join(out, 'scene.glb'));
  for (let i = 0; !sceneOnly && i < 6; i++) {
    for (const variant of ['casual', 'winter', 'summer']) {
      const name = `character-${i}-${variant}.glb`;
      const base64 = await page.evaluate(([i, variant]) => window.exportVariant(i, variant),
        [i, variant]);
      await writeFile(join(out, name), Buffer.from(base64, 'base64'));
      console.log(name);
    }
  }
  if (!sceneOnly) {
    const cigarette = await page.evaluate(() => window.exportCigarette());
    await writeFile(join(out, 'cigarette.glb'), Buffer.from(cigarette, 'base64'));
    console.log('cigarette.glb');
    const vape = await page.evaluate(() => window.exportCigarette(true));
    await writeFile(join(out, 'vape.glb'), Buffer.from(vape, 'base64'));
    console.log('vape.glb');
  }
  await writeFile(join(out, 'manifest.json'), JSON.stringify(report, null, 2) + '\n');
  console.log(report);
} finally {
  await browser.close();
  await rm(scratch, { recursive: true, force: true });
}
