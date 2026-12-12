import { describe, expect, it } from "vitest";
import { parseGhBytesSync } from "../core/blueprint/ghImport";

describe("BinReader.string7 length guard", () => {
  it("rejects encodings needing >5 bytes, a fifth byte > 0x07, or lengths past EOF", () => {
    const cases: Uint8Array[] = [
      // Fifth byte 0x10 > 0x07: 0x10 << 28 wraps to 0 under JS bitwise ops.
      new Uint8Array([0x80, 0x80, 0x80, 0x80, 0x10]),
      // Continuation bit still set on the fifth byte (needs a 6th byte).
      new Uint8Array([0x80, 0x80, 0x80, 0x80, 0x80, 0x01]),
      // Valid Int32-max encoding, but far beyond the remaining bytes.
      new Uint8Array([0xff, 0xff, 0xff, 0xff, 0x07]),
      // Truncated encoding: continuation bit set, then EOF.
      new Uint8Array([0x80]),
      // Declared length overruns the available payload.
      new Uint8Array([0x05, 0x61]),
    ];
    for (const bytes of cases) {
      expect(() => parseGhBytesSync(bytes)).toThrow(
        "Invalid 7-bit string length in GH chunk",
      );
    }
  });
});
