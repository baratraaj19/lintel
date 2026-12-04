// Generates the Lintel app icons: a dark rounded square with a sandstone lintel
// (two posts and a beam) over an amber opening. Original mark, drawn in code so
// every size is crisp. Run with: node scripts/gen-icons.mjs
import { deflateSync } from "node:zlib";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const OUT = join(process.cwd(), "src-tauri", "icons");

const INK = [12, 12, 15, 255];
const STONE = [242, 237, 228, 255];
const AMBER = [232, 161, 74, 255];

function crc32(buffer) {
  let crc = 0xffffffff;
  for (const byte of buffer) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit += 1) {
      crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length, 0);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([length, body, crc]);
}

function encodePng(size, pixels) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8; // bit depth
  header[9] = 6; // RGBA
  const stride = size * 4;
  const raw = Buffer.alloc((stride + 1) * size);
  for (let y = 0; y < size; y += 1) {
    raw[y * (stride + 1)] = 0; // no filter
    pixels.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

function insideRoundedRect(x, y, left, top, width, height, radius) {
  const right = left + width;
  const bottom = top + height;
  if (x < left || x > right || y < top || y > bottom) return false;
  const cx = Math.min(Math.max(x, left + radius), right - radius);
  const cy = Math.min(Math.max(y, top + radius), bottom - radius);
  return (x - cx) ** 2 + (y - cy) ** 2 <= radius ** 2;
}

// Draw the mark in a normalised 0..1 space with 3x supersampling.
function sample(nx, ny) {
  const pad = 0.055;
  if (!insideRoundedRect(nx, ny, pad, pad, 1 - 2 * pad, 1 - 2 * pad, 0.225)) {
    return [0, 0, 0, 0];
  }
  const openLeft = 0.315;
  const openRight = 0.685;
  const postWidth = 0.105;
  const beamTop = 0.245;
  const beamBottom = 0.375;
  const postBottom = 0.775;

  // The opening: a warm light behind the doorway.
  const inOpening =
    nx > openLeft + postWidth * 0.5 &&
    nx < openRight - postWidth * 0.5 &&
    ny > beamBottom &&
    ny < postBottom;
  if (inOpening) {
    const glow = 1 - (ny - beamBottom) / (postBottom - beamBottom);
    return [
      Math.round(INK[0] + (AMBER[0] - INK[0]) * (0.35 + glow * 0.65)),
      Math.round(INK[1] + (AMBER[1] - INK[1]) * (0.35 + glow * 0.65)),
      Math.round(INK[2] + (AMBER[2] - INK[2]) * (0.35 + glow * 0.65)),
      255,
    ];
  }

  // The lintel: one beam across the top, two posts below it.
  const onBeam = ny >= beamTop && ny <= beamBottom && nx >= openLeft && nx <= openRight;
  const onLeftPost =
    nx >= openLeft && nx <= openLeft + postWidth && ny > beamBottom && ny <= postBottom;
  const onRightPost =
    nx >= openRight - postWidth && nx <= openRight && ny > beamBottom && ny <= postBottom;
  if (onBeam || onLeftPost || onRightPost) return STONE;

  return INK;
}

function render(size) {
  const pixels = Buffer.alloc(size * size * 4);
  const samples = 3;
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let sy = 0; sy < samples; sy += 1) {
        for (let sx = 0; sx < samples; sx += 1) {
          const nx = (x + (sx + 0.5) / samples) / size;
          const ny = (y + (sy + 0.5) / samples) / size;
          const [pr, pg, pb, pa] = sample(nx, ny);
          r += pr * pa;
          g += pg * pa;
          b += pb * pa;
          a += pa;
        }
      }
      const count = samples * samples;
      const index = (y * size + x) * 4;
      pixels[index] = Math.round(a === 0 ? 0 : r / a);
      pixels[index + 1] = Math.round(a === 0 ? 0 : g / a);
      pixels[index + 2] = Math.round(a === 0 ? 0 : b / a);
      pixels[index + 3] = Math.round(a / count);
    }
  }
  return encodePng(size, pixels);
}

function encodeIco(entries) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(entries.length, 4);
  const directory = Buffer.alloc(16 * entries.length);
  let offset = 6 + directory.length;
  entries.forEach((entry, index) => {
    const base = index * 16;
    directory[base] = entry.size >= 256 ? 0 : entry.size;
    directory[base + 1] = entry.size >= 256 ? 0 : entry.size;
    directory[base + 2] = 0;
    directory[base + 3] = 0;
    directory.writeUInt16LE(1, base + 4);
    directory.writeUInt16LE(32, base + 6);
    directory.writeUInt32LE(entry.data.length, base + 8);
    directory.writeUInt32LE(offset, base + 12);
    offset += entry.data.length;
  });
  return Buffer.concat([header, directory, ...entries.map((entry) => entry.data)]);
}

function encodeIcns(entries) {
  const chunks = entries.map((entry) => {
    const header = Buffer.alloc(8);
    header.write(entry.type, 0, 4, "ascii");
    header.writeUInt32BE(entry.data.length + 8, 4);
    return Buffer.concat([header, entry.data]);
  });
  const body = Buffer.concat(chunks);
  const header = Buffer.alloc(8);
  header.write("icns", 0, 4, "ascii");
  header.writeUInt32BE(body.length + 8, 4);
  return Buffer.concat([header, body]);
}

mkdirSync(OUT, { recursive: true });
const sizes = [16, 32, 48, 64, 128, 256, 512, 1024];
const rendered = new Map();
for (const size of sizes) rendered.set(size, render(size));

const named = {
  "32x32.png": 32,
  "128x128.png": 128,
  "128x128@2x.png": 256,
  "icon.png": 512,
  "Square30x30Logo.png": 30,
  "Square44x44Logo.png": 44,
  "Square71x71Logo.png": 71,
  "Square89x89Logo.png": 89,
  "Square107x107Logo.png": 107,
  "Square142x142Logo.png": 142,
  "Square150x150Logo.png": 150,
  "Square284x284Logo.png": 284,
  "Square310x310Logo.png": 310,
  "StoreLogo.png": 50,
};
for (const [name, size] of Object.entries(named)) {
  const data = rendered.get(size) ?? render(size);
  writeFileSync(join(OUT, name), data);
}

writeFileSync(
  join(OUT, "icon.ico"),
  encodeIco([16, 32, 48, 64, 128, 256].map((size) => ({ size, data: rendered.get(size) }))),
);

writeFileSync(
  join(OUT, "icon.icns"),
  encodeIcns([
    { type: "icp4", data: rendered.get(16) },
    { type: "icp5", data: rendered.get(32) },
    { type: "ic07", data: rendered.get(128) },
    { type: "ic08", data: rendered.get(256) },
    { type: "ic09", data: rendered.get(512) },
    { type: "ic10", data: rendered.get(1024) },
  ]),
);

console.log(`wrote icons to ${dirname(join(OUT, "icon.png"))}`);
