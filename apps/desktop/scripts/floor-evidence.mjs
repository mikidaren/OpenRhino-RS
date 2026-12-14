// Local developer check only. Review the exact UTF-8 DXF and author the decision
// yourself; a matching digest binds the bytes but cannot authenticate approval.
// From apps/desktop: node_modules/.bin/vite-node --script scripts/floor-evidence.mjs plan.dxf plan approval.json
// Replace <digest> with the lowercase SHA-256 of plan.dxf. Handles in X,Y,Z order.
// {"sourceId":"plan","revision":"<digest>","decision":"approved","units":"mm","name":"Floor","min":[100,200,300],"max":[6100,4200,3600],"handles":["A0","A1","A2"]}
// Use plain JSON (no escapes). Output: one verified record, not a scene commit.
import { createHash } from "node:crypto";
import { readFileSync, statSync } from "node:fs";
import { resolveFloorBounds } from "../src/app/floorEvidence.ts";

function read(file, limit) {
  const stat = statSync(file);
  if (!stat.isFile() || stat.size > limit) throw Error();
  const bytes = readFileSync(file);
  if (bytes.length > limit || bytes.includes(0)) throw Error();
  return bytes;
}

try {
  const [file, sourceId, decision, ...extra] = process.argv.slice(2);
  if (extra.length || !/\.dxf$/i.test(file) || !/\.json$/i.test(decision) ||
      !sourceId || !/^[A-Za-z0-9_-]{1,64}$/.test(sourceId)) throw Error();
  const utf8 = new TextDecoder("utf-8", {fatal:true});
  const raw = utf8.decode(read(decision, 4096));
  const approved = JSON.parse(raw);
  // Flat ASCII schema: reject duplicate keys, escaped forms and rounded numbers.
  if (raw.includes("\\") || JSON.stringify(approved) !== raw.replace(/"[^"]*"|\s+/g, s => s.startsWith('"') ? s : "") ||
      !Array.isArray(approved.handles) || !approved.handles.every(h => typeof h === "string")) throw Error();
  const bytes = read(file, 16 * 1024 * 1024);
  const revision = createHash("sha256").update(bytes).digest("hex");
  const result = resolveFloorBounds({sourceId, revision, dxf:utf8.decode(bytes)}, approved);
  if (!result) throw Error();
  console.log(JSON.stringify(result));
} catch {
  console.error('{"error":"FLOOR_EVIDENCE_REJECTED"}');
  process.exitCode = 1;
}
