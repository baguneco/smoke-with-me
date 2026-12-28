import { readdir, readFile } from 'node:fs/promises';
import validator from 'gltf-validator';

const dir = new URL('./glb/', import.meta.url);
const files = (await readdir(dir)).filter(x => x.endsWith('.glb')).sort();
if (files.length !== 25 && files.length !== 27)
  throw Error(`Expected 25 or 27 GLBs, found ${files.length}`);
for (const name of files) {
  const bytes = new Uint8Array(await readFile(new URL(name, dir)));
  const report = await validator.validateBytes(bytes, { uri: name });
  if (report.issues.numErrors || report.issues.numWarnings)
    throw Error(`${name}: ${JSON.stringify(report.issues.messages.slice(0, 5))}`);
  const jsonSize = new DataView(bytes.buffer, bytes.byteOffset).getUint32(12, true);
  const data = JSON.parse(new TextDecoder().decode(bytes.subarray(20, 20 + jsonSize)));
  if (!data.meshes?.length) throw Error(`${name}: no meshes`);
  if (/^character-[0-5]\.glb$/.test(name) &&
      (!data.skins?.length || data.animations?.map(a => a.name).join(',') !== 'Idle,Hello'))
    throw Error(`${name}: expected skin, Idle and Hello`);
  if (name === 'scene.glb' && data.animations?.[0]?.name !== 'Street_42s')
    throw Error('scene.glb: missing street clip');
  console.log(name, `${data.meshes.length} meshes`, `${data.animations?.length || 0} clips`);
}
