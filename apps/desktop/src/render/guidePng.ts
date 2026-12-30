import { zlibSync } from "three/examples/jsm/libs/fflate.module.js";

// Canvas converts gray samples to 8-bit RGB. Write the depth row bytes
// directly, preserving 16-bit samples through a Photoshop round trip.
const crcTable = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
  return n;
});
function chunk(name: string, bytes: Uint8Array) {
  const out = new Uint8Array(bytes.length + 12);
  const view = new DataView(out.buffer);
  view.setUint32(0, bytes.length);
  out.set(new TextEncoder().encode(name), 4);
  out.set(bytes, 8);
  let crc = 0xffffffff;
  for (let i = 4; i < out.length - 4; i++) crc = crcTable[(crc ^ out[i]) & 255] ^ (crc >>> 8);
  view.setUint32(out.length - 4, ~crc);
  return out;
}
export function guidePng(width: number, height: number, channels: 1 | 2 | 3 | "gray-alpha", pixels: Uint8Array) {
  if (!Number.isInteger(width) || width <= 0 || !Number.isInteger(height) || height <= 0) {
    throw RangeError("Invalid PNG dimensions");
  }
  const header = new Uint8Array(13),
    view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header[8] = channels === 2 ? 16 : 8;
  header[9] = channels === "gray-alpha" ? 4 : channels === 3 ? 2 : 0;
  const info = chunk("IHDR", header),
    image = chunk("IDAT", zlibSync(pixels, { level: 3 })),
    end = chunk("IEND", new Uint8Array());
  const png = new Uint8Array(8 + info.length + image.length + end.length);
  png.set([137, 80, 78, 71, 13, 10, 26, 10]);
  png.set(info, 8);
  png.set(image, 8 + info.length);
  png.set(end, 8 + info.length + image.length);
  return png;
}
