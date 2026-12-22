// A tab must show a drawing: counts distinct colours in the middle of the screenshot.
// check-office.mjs <png> [fewest colours] [largest share of one colour]
import fs from 'node:fs';
import zlib from 'node:zlib';

const buf = fs.readFileSync(process.argv[2]);
let pos = 8, w = 0, h = 0, ch = 4;
const idat = [];
while (pos < buf.length) {
  const len = buf.readUInt32BE(pos), type = buf.toString('ascii', pos + 4, pos + 8), body = buf.subarray(pos + 8, pos + 8 + len);
  if (type === 'IHDR') { w = body.readUInt32BE(0); h = body.readUInt32BE(4); ch = body[9] === 6 ? 4 : 3; }
  if (type === 'IDAT') idat.push(body);
  pos += 12 + len;
}
const raw = zlib.inflateSync(Buffer.concat(idat));
const stride = w * ch;
const px = Buffer.alloc(stride * h);
const paeth = (a, b, c) => { const p = a + b - c, x = Math.abs(p - a), y = Math.abs(p - b), z = Math.abs(p - c); return x <= y && x <= z ? a : y <= z ? b : c; };
for (let y = 0; y < h; y++) {
  const f = raw[y * (stride + 1)];
  for (let x = 0; x < stride; x++) {
    const v = raw[y * (stride + 1) + 1 + x];
    const a = x >= ch ? px[y * stride + x - ch] : 0, b = y ? px[(y - 1) * stride + x] : 0, c = x >= ch && y ? px[(y - 1) * stride + x - ch] : 0;
    px[y * stride + x] = (v + [0, a, b, (a + b) >> 1, paeth(a, b, c)][f]) & 255;
  }
}
const colours = new Map();
let n = 0;
for (let y = Math.floor(h * 0.25); y < h * 0.8; y += 6)
  for (let x = Math.floor(w * 0.1); x < w * 0.9; x += 6) {
    const i = y * stride + x * ch, k = `${px[i] >> 3},${px[i + 1] >> 3},${px[i + 2] >> 3}`;
    colours.set(k, (colours.get(k) || 0) + 1);
    n++;
  }
const top = Math.max(...colours.values()) / n;
console.log(`${process.argv[2]}: ${colours.size} colours, dominant ${(top * 100).toFixed(1)} %`);
if (colours.size < Number(process.argv[3] || 60) || top > Number(process.argv[4] || 0.8)) { console.error('The screen is blank'); process.exit(1); }
