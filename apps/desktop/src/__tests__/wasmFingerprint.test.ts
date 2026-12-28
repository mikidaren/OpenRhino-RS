// @ts-expect-error -- no @types/node in frontend tsconfig; Vitest runs in Node
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
// @ts-expect-error -- no @types/node in frontend tsconfig; Vitest runs in Node
import { tmpdir } from "node:os";
// @ts-expect-error -- no @types/node in frontend tsconfig; Vitest runs in Node
import { join } from "node:path";
import { describe, expect, it } from "vitest";
// @ts-expect-error -- plain ESM helper script
import { computeWasmFingerprint, readStamp, writeStamp } from "../../scripts/wasmFingerprint.mjs";

describe("wasmFingerprint", () => {
  it("hashes inputs deterministically, ignores target/.git, detects edits/extra changes, and round-trips stamps", () => {
    const root = mkdtempSync(join(tmpdir(), "tomo-wasm-fp-"));
    try {
      mkdirSync(join(root, "crate", "src"), { recursive: true });
      mkdirSync(join(root, "crate", "target"), { recursive: true });
      mkdirSync(join(root, "crate", ".git"), { recursive: true });
      writeFileSync(join(root, "crate", "Cargo.toml"), "[package]\nname = \"demo\"\n");
      writeFileSync(join(root, "crate", "src", "lib.rs"), "pub fn v() -> i32 { 1 }\n");
      writeFileSync(join(root, "crate", "target", "ignored.bin"), "aaa");
      writeFileSync(join(root, "crate", ".git", "HEAD"), "ref: refs/heads/main\n");

      const opts = {
        rootDir: root,
        files: ["crate/Cargo.toml"],
        dirs: ["crate"],
        extra: { bindgenVersion: "0.2.130", features: [] as string[] },
      };
      const a = computeWasmFingerprint(opts);
      const b = computeWasmFingerprint(opts);
      expect(a.sha256).toBe(b.sha256);
      expect(a.fileCount).toBe(2);

      // Mutating ignored dirs does not change fingerprint.
      writeFileSync(join(root, "crate", "target", "ignored.bin"), "bbb");
      writeFileSync(join(root, "crate", ".git", "HEAD"), "detached\n");
      expect(computeWasmFingerprint(opts).sha256).toBe(a.sha256);

      // Mutating source file changes fingerprint.
      writeFileSync(join(root, "crate", "src", "lib.rs"), "pub fn v() -> i32 { 2 }\n");
      expect(computeWasmFingerprint(opts).sha256).not.toBe(a.sha256);

      // Mutating extra metadata changes fingerprint.
      const c = computeWasmFingerprint({ ...opts, extra: { bindgenVersion: "0.2.130", features: ["handles"] } });
      expect(c.sha256).not.toBe(computeWasmFingerprint(opts).sha256);

      // Stamp round-trip.
      const stampPath = join(root, ".wasm-cache", "demo.stamp.json");
      expect(readStamp(stampPath)).toBeNull();
      writeStamp(stampPath, { sha256: a.sha256, fileCount: a.fileCount });
      expect(readStamp(stampPath)).toEqual({ sha256: a.sha256, fileCount: a.fileCount });
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});
