// Optional: export the two bundled characters from ../yunagi-studio.
import { chromium } from 'playwright';
import { access, mkdir } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { resolve, join } from 'node:path';
import { pathToFileURL } from 'node:url';

const studio = resolve(import.meta.dirname, '../../yunagi-studio');
await access(join(studio, 'index.html'));
await access(join(studio, 'examples/Maple.yunagi'));
const out = resolve(import.meta.dirname, 'glb');
await mkdir(out, { recursive: true });
const browserPath = process.env.CHROMIUM_PATH || execFileSync('which', ['chromium'], { encoding: 'utf8' }).trim();
const browser = await chromium.launch({ executablePath: browserPath });
try {
  const page = await browser.newPage({ acceptDownloads: true });
  await page.goto(pathToFileURL(join(studio, 'index.html')).href);
  const save = async name => {
    const pending = page.waitForEvent('download');
    await page.locator('#export').click();
    await (await pending).saveAs(join(out, name));
    console.log(name);
  };
  await save('studio-mikan.glb');
  await page.setInputFiles('#file', join(studio, 'examples/Maple.yunagi'));
  await page.waitForFunction(() => /已打开工程|Project opened/.test(document.querySelector('#note')?.textContent));
  await save('studio-maple.glb');
} finally {
  await browser.close();
}
