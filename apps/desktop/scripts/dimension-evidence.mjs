// Developer-only, one local text DXF and one top-level handle. No scene import or provider.
// UTF-8 by default (<=16 MiB). Malformed UTF-8 fails with INVALID_UTF8; no GBK fallback.
// DXF 2007+ uses UTF-8, even if it retains an older ANSI codepage in the header.
// Conflicting legacy/unknown formats are rejected, not guessed or transcoded.
// From apps/desktop with dev dependencies already installed:
//   node_modules/.bin/vite-node --script scripts/dimension-evidence.mjs plan.dxf plan-r7 A1
// Append --encoding gbk ONLY for known GBK bytes with a unique ANSI_936 header
// and AC1009/AC1012/AC1014/AC1015/AC1018. No sniffing or universal mixed-byte detection.
// The whole file must decode strictly; dual-decode heuristics apply to returned fields only.
// Supply the revision from your own file workflow. It is echoed, not verified.
// Success: one JSON line, raw drawing units, null for absent fields. A file value
// is not approval to build. Failure: exit 1 with a short error code on stderr.
import { readFileSync, statSync } from "node:fs";
import { lookupDimension } from "../src/cad/tomoCad.ts";

const [file, revision, handle, ...extra] = process.argv.slice(2);
try {
  const gbk = extra.length === 2 && extra[0] === "--encoding" && extra[1] === "gbk";
  if (!file || revision === undefined || handle === undefined || (extra.length && !gbk)) throw Error("USAGE");
  if (!/\.dxf$/i.test(file)) throw Error("INVALID_DXF");
  const stat = statSync(file);
  if (!stat.isFile() || stat.size > 16 * 1024 * 1024) throw Error("INVALID_FILE");
  const bytes = readFileSync(file);
  if (bytes.includes(0)) throw Error("INVALID_DXF");
  console.log(JSON.stringify(lookupDimension(bytes, revision, handle, gbk ? "gbk" : "utf-8")));
} catch (err) {
  // Never print paths, source text or exception stacks.
  const code = err instanceof Error && /^[A-Z][A-Z0-9_]{1,31}$/.test(err.message) ? err.message : "READ_FAILED";
  console.error(JSON.stringify({error:code}));
  process.exitCode = 1;
}
