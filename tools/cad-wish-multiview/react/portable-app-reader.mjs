// Test-only stdin bridge for independent Python comparison to the same
// portable analyzer used by the App worker. Never gives an expected result to App.
import { readFileSync } from "node:fs";
import { readPairedDrawing } from "../../../apps/desktop/src/ai/paired-drawing-evidence/read-paired-drawing.mjs";

const bytes=Uint8Array.from(readFileSync(0));
const report=await readPairedDrawing(bytes.buffer,new AbortController().signal);
const {unitProvenance:_uiAttribution,...portableReport}=report??{};
process.stdout.write(JSON.stringify(portableReport));
