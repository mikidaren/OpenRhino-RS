// Regression after removing the old TS BSP and its triangle seam repair.
// Run after npm run build, or pass another matching generated-WASM directory.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const generated = process.argv[2]
  ? pathToFileURL(resolve(process.argv[2]) + "/")
  : new URL("../src/api/generated/", import.meta.url);
const kernel = await import(new URL("prism.js", generated).href);
kernel.initSync({ module: await readFile(new URL("prism_bg.wasm", generated)) });
const point = (x, y, z) => ({ x, y, z });
function session(documentId) {
  let revision = 0;
  function send(op, fields = {}) {
    return JSON.parse(kernel.session_command_v2(JSON.stringify({
      protocolVersion: 2, documentId, op, ...fields,
    })));
  }
  function success(reply, next) {
    assert.equal(reply.ok, true, JSON.stringify(reply));
    assert.equal(reply.revision, revision + next);
    revision = reply.revision;
    return reply.result;
  }
  const execute = command => send("execute", { expectedRevision: revision, command });
  success(send("open"), 0);
  return {
    box(id, origin, width, depth, height) {
      success(execute({ type: "box", id, width, depth, height, placement: {
        origin, x_axis: point(1, 0, 0), y_axis: point(0, 1, 0), normal: point(0, 0, 1),
      } }), 1);
    },
    boolean: operation => execute({ type: "boolean", operation, left: "left", right: "right" }),
    success,
    geometry() {
      return success(send("read", { expectedRevision: revision, chordTolerance: 0.001 }), 0);
    },
    archive() {
      const { archive } = success(send("checkpoint", { expectedRevision: revision }), 0);
      assert.equal(typeof archive, "string");
      return archive;
    },
    mass(entity) {
      const { reply } = success(execute({ type: "mass_properties", entity }), 0);
      return reply.output.value;
    },
    undo() { success(execute({ type: "undo" }), 1); },
    redo() { success(execute({ type: "redo" }), 1); },
    close() { success(send("close", { expectedRevision: revision }), 0); },
  };
}

for (const [operation, volume, area] of [["union", 15, 42], ["difference", 7, 24], ["intersection", 1, 6]]) {
  const doc = session(operation);
  doc.box("left", point(0, 0, 0), 2, 2, 2);
  doc.box("right", point(1, 1, 1), 2, 2, 2);
  const before = doc.geometry();
  assert.equal(before.views.length, 2);
  doc.success(doc.boolean(operation), 1);
  const after = doc.geometry();
  assert.deepEqual(after.views.map(view => view.entityId), ["left"]);
  assert.equal(after.undoDepth, before.undoDepth + 1);
  assert.equal(doc.mass("left").volume, volume);
  assert.equal(doc.mass("left").area, area);
  doc.undo();
  assert.deepEqual(doc.geometry().views, before.views);
  doc.redo();
  assert.deepEqual(doc.geometry().views, after.views);
  doc.close();
  console.log(operation, volume, area);
}

// This floor-level fixture used to depend on bespoke TS approximation.
// Accept a certified result when the Rust solver covers the topology.
for (const [name, bottom, top] of [["coplanar-door", 0, 2], ["through-floor-door", -0.5, 2]]) {
  const doc = session(name);
  doc.box("left", point(0, 0, 0), 6, 0.25, 3.5);
  doc.box("right", point(2, -0.125, bottom), 1, 0.5, top - bottom);
  const before = doc.archive();
  const reply = doc.boolean("difference");
  if (reply.ok) {
    doc.success(reply, 1);
    assert.deepEqual(doc.geometry().views.map(view => view.entityId), ["left"]);
    assert.equal(doc.mass("left").volume, 4.75);
    assert.equal(doc.mass("left").area, 43.75);
    console.log(name, "certified exact doorway");
  } else {
    assert.equal(reply.error.code, "geometryRejected");
    assert.equal(doc.archive(), before, "unsupported topology must not change geometry or history");
    console.log(name, "explicitly refused with unchanged exact checkpoint");
  }
  doc.close();
}
