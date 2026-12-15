import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

// Pure-Node PNG + ICO generator for Orivon desktop, Tauri & Android icons (zero external binary deps)
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const t = Buffer.from(type, 'ascii');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([t, data])), 0);
  return Buffer.concat([len, t, data, crc]);
}

function renderOrivonPng(size) {
  const raw = Buffer.alloc((size * 4 + 1) * size);
  const cx = size / 2;
  const cy = size / 2;
  const outerR = size * 0.34;
  const innerR = size * 0.23;

  for (let y = 0; y < size; y++) {
    const rowStart = y * (size * 4 + 1);
    raw[rowStart] = 0; // filter none
    for (let x = 0; x < size; x++) {
      const idx = rowStart + 1 + x * 4;
      const dx = x - cx;
      const dy = y - cy;
      const dist = Math.hypot(dx, dy);

      // Rounded rect background (#0B0F17)
      let r = 11, g = 15, b = 23, a = 255;

      // Gradient factor
      const t = Math.min(1, Math.max(0, (x + y) / (2 * size)));
      const gr = Math.round(6 + (79 - 6) * t);
      const gg = Math.round(182 + (70 - 182) * t);
      const gb = Math.round(212 + (229 - 212) * t);

      // Orbital ring
      if (dist <= outerR && dist >= innerR) {
        r = gr; g = gg; b = gb;
      }

      // Center play triangle
      const tx = (x - cx) / size;
      const ty = (y - cy) / size;
      if (tx >= -0.07 && tx <= 0.14) {
        const maxY = 0.13 * (1 - (tx + 0.07) / 0.21);
        if (Math.abs(ty) <= maxY) {
          r = gr; g = gg; b = gb;
        }
      }

      // Top orbital node
      const nodeDist = Math.hypot(x - cx, y - (cy - size * 0.285));
      if (nodeDist <= size * 0.045) {
        r = 34; g = 211; b = 238;
      }

      raw[idx] = r;
      raw[idx + 1] = g;
      raw[idx + 2] = b;
      raw[idx + 3] = a;
    }
  }

  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const idat = zlib.deflateSync(raw);
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', idat),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

function buildIco(pngBuffers, sizes) {
  const count = pngBuffers.length;
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2); // ICO
  header.writeUInt16LE(count, 4);

  const entries = [];
  let offset = 6 + count * 16;
  for (let i = 0; i < count; i++) {
    const s = sizes[i];
    const buf = pngBuffers[i];
    const entry = Buffer.alloc(16);
    entry[0] = s >= 256 ? 0 : s;
    entry[1] = s >= 256 ? 0 : s;
    entry[2] = 0;
    entry[3] = 0;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(buf.length, 8);
    entry.writeUInt32LE(offset, 12);
    offset += buf.length;
    entries.push(entry);
  }
  return Buffer.concat([header, ...entries, ...pngBuffers]);
}

const root = process.cwd();
const tauriIcons = path.join(root, 'apps', 'desktop', 'src-tauri', 'icons');
const publicBrand = path.join(root, 'apps', 'desktop', 'public', 'brand');
fs.mkdirSync(tauriIcons, { recursive: true });
fs.mkdirSync(publicBrand, { recursive: true });

const p32 = renderOrivonPng(32);
const p64 = renderOrivonPng(64);
const p128 = renderOrivonPng(128);
const p256 = renderOrivonPng(256);
const p512 = renderOrivonPng(512);

fs.writeFileSync(path.join(tauriIcons, '32x32.png'), p32);
fs.writeFileSync(path.join(tauriIcons, '128x128.png'), p128);
fs.writeFileSync(path.join(tauriIcons, '128x128@2x.png'), p256);
fs.writeFileSync(path.join(tauriIcons, 'icon.png'), p512);
fs.writeFileSync(path.join(tauriIcons, 'icon.ico'), buildIco([p32, p64, p128, p256], [32, 64, 128, 256]));
fs.writeFileSync(path.join(publicBrand, 'orivon-512.png'), p512);

console.log('Generated Orivon PNG & ICO brand assets successfully.');
