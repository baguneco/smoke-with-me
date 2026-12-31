import { readdir, readFile } from 'node:fs/promises';
import validator from 'gltf-validator';

const dir = new URL('./glb/', import.meta.url);
const files = (await readdir(dir)).filter(x => x.endsWith('.glb')).sort();
const expected = new Set(['scene.glb', 'cigarette.glb', 'vape.glb']);
for (let i = 0; i < 6; i++) {
  expected.add(`character-${i}.glb`);
  for (const outfit of ['casual', 'winter', 'summer'])
    expected.add(`character-${i}-${outfit}.glb`);
}
const studios = ['studio-maple.glb', 'studio-mikan.glb'];
if (studios.some(name => files.includes(name)))
  studios.forEach(name => expected.add(name));
if (files.length !== expected.size || files.some(name => !expected.has(name))) {
  const missing = [...expected].filter(name => !files.includes(name)).join(', ') || 'none';
  const extra = files.filter(name => !expected.has(name)).join(', ') || 'none';
  throw Error(`Unexpected GLB set: missing ${missing}; extra ${extra}`);
}
for (const name of files) {
  const bytes = new Uint8Array(await readFile(new URL(name, dir)));
  const report = await validator.validateBytes(bytes, { uri: name });
  if (report.issues.numErrors || report.issues.numWarnings)
    throw Error(`${name}: ${JSON.stringify(report.issues.messages.slice(0, 5))}`);
  const jsonSize = new DataView(bytes.buffer, bytes.byteOffset).getUint32(12, true);
  const data = JSON.parse(new TextDecoder().decode(bytes.subarray(20, 20 + jsonSize)));
  if (!data.meshes?.length) throw Error(`${name}: no meshes`);
  if (/^character-[0-5]\.glb$/.test(name)) {
    if (!data.skins?.length || data.animations?.map(a => a.name).join(',') !== 'Idle,Hello')
      throw Error(`${name}: expected skin, Idle and Hello`);
    if (data.images?.filter(image => image.name?.startsWith('face-look')).length !== 15)
      throw Error(`${name}: expected 15 gaze textures`);
  }
  const role = key => data.nodes.filter(node => node.extras?.sourceRole === key);
  if (name === 'cigarette.glb' &&
      (data.meshes.length !== 5 || role('cigaretteTip').length !== 1))
    throw Error('cigarette.glb: expected five parts and one lit tip');
  if (name === 'vape.glb' && (data.meshes.length !== 8 || role('vapeLed').length !== 1))
    throw Error('vape.glb: expected eight parts and one LED');
  if (/^character-[0-5]-(casual|summer|winter)\.glb$/.test(name)) {
    const tails = role('tail');
    if (tails.length !== 1) throw Error(name + ': expected one tail');
    const mesh = data.meshes[tails[0].mesh].primitives[0];
    const pos = data.accessors[mesh.attributes.POSITION];
    if (![96, 540].includes(pos.count) || pos.max[0] - pos.min[0] < 0.2 || pos.max[1] - pos.min[1] < 0.2)
      throw Error(name + ': missing or degenerate tail geometry');
  }
  if (name === 'scene.glb') {
    if (data.animations?.[0]?.name !== 'Street_42s') throw Error('scene.glb: missing street clip');
    const counts = { sky: 1, apartments: 1, roadReflection: 19, crossLight: 20,
      beaconLamp: 3, beaconGlow: 3, snowbanks: 1, phoneShade: 1,
      pack: 1, packLid: 1 };
    for (const [key, count] of Object.entries(counts)) {
      if (role(key).length !== count) throw Error('scene.glb: unexpected node count for ' + key);
    }
    const rooms = role('apartments')[0];
    const states = rooms.extras.windowStates;
    const windows = data.meshes[rooms.mesh].primitives[0];
    if (states?.length !== 530 || !states.every(state => [0, 1, 2].includes(state)) ||
        data.accessors[windows.attributes.COLOR_0]?.count !== states.length * 4)
      throw Error('scene.glb: invalid apartment states or window colors');
  }
  console.log(name, `${data.meshes.length} meshes`, `${data.animations?.length || 0} clips`);
}
