// Pure Node generator for a crisp 32x32 RGBA Scout Windows .ico file
// Matches Scout's exact colors: #6E6B6B outer stroke, #F4EDE1 cream ring, #E04F4F saloon red face, #111111 dot eyes
import fs from 'node:fs';
import path from 'node:path';

const size = 32;
const pixels = Buffer.alloc(size * size * 4);

function setPixel(x, y, r, g, b, a) {
  // BMP in ICO is stored bottom-up, BGRA
  const row = size - 1 - y;
  const idx = (row * size + x) * 4;
  pixels[idx] = b;
  pixels[idx + 1] = g;
  pixels[idx + 2] = r;
  pixels[idx + 3] = a;
}

const cx = 15.5;
const cy = 15.5;

for (let y = 0; y < size; y++) {
  for (let x = 0; x < size; x++) {
    const dx = x - cx;
    const dy = y - cy;
    const dist = Math.hypot(dx, dy);

    // Eyes (scaled from 48x48: left 18.5,19 -> 12.3,12.7; right 26.5,19 -> 17.7,12.7; r=2.3)
    const dLeftEye = Math.hypot(x - 12.2, y - 12.6);
    const dRightEye = Math.hypot(x - 17.8, y - 12.6);

    if (dist > 15.2) {
      setPixel(x, y, 0, 0, 0, 0);
    } else if (dist > 12.6) {
      // Charcoal outer stroke #6E6B6B
      setPixel(x, y, 0x6e, 0x6b, 0x6b, 255);
    } else if (dist > 9.6) {
      // Warm cream ring #F4EDE1
      setPixel(x, y, 0xf4, 0xed, 0xe1, 255);
    } else if (dist > 8.6) {
      // Inner dark outline #1A0E0A
      setPixel(x, y, 0x1a, 0x0e, 0x0a, 255);
    } else if (dLeftEye <= 2.1 || dRightEye <= 2.1) {
      // Dot eyes #111111
      setPixel(x, y, 0x11, 0x11, 0x11, 255);
    } else {
      // Saloon coral red face #E04F4F
      setPixel(x, y, 0xe0, 0x4f, 0x4f, 255);
    }
  }
}

const andMaskRowBytes = Math.ceil(size / 32) * 4;
const andMask = Buffer.alloc(andMaskRowBytes * size);

const bmpHeader = Buffer.alloc(40);
bmpHeader.writeUInt32LE(40, 0); // header size
bmpHeader.writeInt32LE(size, 4); // width
bmpHeader.writeInt32LE(size * 2, 8); // height (XOR + AND)
bmpHeader.writeUInt16LE(1, 12); // planes
bmpHeader.writeUInt16LE(32, 14); // bpp
bmpHeader.writeUInt32LE(0, 16); // BI_RGB
bmpHeader.writeUInt32LE(pixels.length + andMask.length, 20);

const imageData = Buffer.concat([bmpHeader, pixels, andMask]);

const icoHeader = Buffer.alloc(6);
icoHeader.writeUInt16LE(0, 0); // reserved
icoHeader.writeUInt16LE(1, 2); // ICO type
icoHeader.writeUInt16LE(1, 4); // count

const dirEntry = Buffer.alloc(16);
dirEntry.writeUInt8(size, 0);
dirEntry.writeUInt8(size, 1);
dirEntry.writeUInt8(0, 2);
dirEntry.writeUInt8(0, 3);
dirEntry.writeUInt16LE(1, 4);
dirEntry.writeUInt16LE(32, 6);
dirEntry.writeUInt32LE(imageData.length, 8);
dirEntry.writeUInt32LE(6 + 16, 12);

const ico = Buffer.concat([icoHeader, dirEntry, imageData]);
const outPath = path.resolve(process.cwd(), 'src-tauri', 'icons', 'icon.ico');
fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, ico);
console.log(`Generated Scout icon at ${outPath} (${ico.length} bytes)`);
