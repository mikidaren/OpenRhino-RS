/** Convert the public #592 synthetic source using the ordinary editable CAD importer. */
import { readFileSync, writeFileSync } from "node:fs";
import { cadDocumentToScene, parseDxfText } from "../src/cad/tomoCad";
import { serializeTomo3DProject } from "../src/core/projectIO";

const [, , input, output] = process.argv;
if (!input || !output) throw Error("Usage: vite-node scripts/pack1-cad-project.ts source.dxf project.tomo3d.json");
const imported = cadDocumentToScene(parseDxfText(readFileSync(input, "utf8")), { centerToOrigin: false });
writeFileSync(output, serializeTomo3DProject({
  name: "Pack 1 synthetic CAD",
  savedAt: "2020-01-01T00:00:00.000Z",
  displayMode: "concept",
  meshes: imported.meshes,
  curves: imported.curves,
  annotations: imported.annotations,
  layers: imported.layers.map(layer => ({ name: layer.name, color: layer.rgb })),
}));
console.log(JSON.stringify(imported.stats));
