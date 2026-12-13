// Regenerate the checked-in artwork on macOS with bun scripts/desktop-icons.cjs
// after installing the docs dependencies. Normal app builds use the assets directly.
const sharp = require('../docs/node_modules/sharp');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');

async function generate() {
  process.chdir(path.join(__dirname, '..'));
  const output = 'desktop/icons';
  const template = fs.readFileSync('design/sensei/teacher.svg');
  await sharp(template, { density: 288 }).resize(36).png().toFile(output + '/template.png');

  const artwork = fs.readFileSync('design/sensei/teacher-app.svg');
  await sharp(artwork).resize(128).png().toFile(output + '/window.png');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'sensei-icons-'));
  const set = path.join(tmp, 'Sensei.iconset');
  try {
    fs.mkdirSync(set);
    // Leave space around the rounded tile to align it with other Finder icons.
    const tile = await sharp(artwork).resize(824).extend({
      top: 100, bottom: 100, left: 100, right: 100, background: '#00000000'
    }).png().toBuffer();
    for (const size of [16, 32, 128, 256, 512]) {
      for (const scale of [1, 2]) {
        const name = 'icon_' + size + 'x' + size + (scale === 2 ? '@2x' : '') + '.png';
        await sharp(tile).resize(size * scale).png().toFile(path.join(set, name));
      }
    }
    execFileSync('iconutil', ['-c', 'icns', set, '-o', output + '/Sensei.icns']);
  } finally {
    fs.rmSync(tmp, { recursive: true });
  }
}
generate().catch(error => { console.error(error); process.exitCode = 1; });
