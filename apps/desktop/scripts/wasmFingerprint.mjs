import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const SKIP_DIRS = new Set(["target", ".git", "node_modules", "dist", ".wasm-cache"]);

function collectFiles(rootDir, currentDir, out) {
  let entries;
  try {
    entries = readdirSync(currentDir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name)) continue;
      collectFiles(rootDir, join(currentDir, entry.name), out);
    } else if (entry.isFile()) {
      const fullPath = join(currentDir, entry.name);
      const relPath = relative(rootDir, fullPath).replace(/\\/g, "/");
      out.add(relPath);
    }
  }
}

export function computeWasmFingerprint({ rootDir, dirs = [], files = [], extra = {} }) {
  const collected = new Set();
  for (const rel of files) {
    const full = join(rootDir, rel);
    if (existsSync(full)) collected.add(rel.replace(/\\/g, "/"));
  }
  for (const relDir of dirs) {
    collectFiles(rootDir, join(rootDir, relDir), collected);
  }
  const sorted = [...collected].sort();
  const hash = createHash("sha256");
  hash.update(JSON.stringify(extra));
  hash.update("\0");
  for (const relPath of sorted) {
    hash.update(relPath);
    hash.update("\0");
    hash.update(readFileSync(join(rootDir, relPath)));
    hash.update("\0");
  }
  return { sha256: hash.digest("hex"), fileCount: sorted.length };
}

export function readStamp(stampPath) {
  try {
    return JSON.parse(readFileSync(stampPath, "utf8"));
  } catch {
    return null;
  }
}

export function writeStamp(stampPath, data) {
  mkdirSync(join(stampPath, ".."), { recursive: true });
  writeFileSync(stampPath, JSON.stringify(data, null, 2) + "\n", "utf8");
}
