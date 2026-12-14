// Developer-only, one local UTF-8 DXF and one top-level handle. No scene import or provider.
// UTF-8 only (<=16 MiB). Malformed UTF-8 fails with INVALID_UTF8; no GBK fallback.
// Non-ASCII with a conflicting codepage declaration is rejected, not transcoded.
// From apps/desktop with dev dependencies already installed:
//   node_modules/.bin/vite-node --script scripts/dimension-evidence.mjs plan.dxf plan-r7 A1
// Supply the revision from your own file workflow. It is echoed, not verified.
// Success: one JSON line, raw drawing units, null for absent fields. A file value
// is not approval to build. Failure: exit 1 with a short error code on stderr.
import { readFileSync, statSync } from "node:fs";
import { lookupDimension } from "../src/cad/tomoCad.ts";

const [file, revision, handle, ...extra] = process.argv.slice(2);
try {
  if (!file || revision === undefined || handle === undefined || extra.length) throw Error("USAGE");
  if (!/\.dxf$/i.test(file)) throw Error("INVALID_DXF");
  const stat = statSync(file);
  if (!stat.isFile() || stat.size > 16 * 1024 * 1024) throw Error("INVALID_FILE");
  const bytes = readFileSync(file);
  if (bytes.includes(0)) throw Error("INVALID_DXF");
  console.log(JSON.stringify(lookupDimension(bytes, revision, handle)));
} catch (err) {
  // Never print paths, source text or exception stacks.
  const code = err instanceof Error && /^[A-Z][A-Z0-9_]{1,31}$/.test(err.message) ? err.message : "READ_FAILED";
  console.error(JSON.stringify({error:code}));
  process.exitCode = 1;
}
