import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { importCadFileBytes } from "../../core/geometry/cadIoImport";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../../core/projectIO";
import { DocumentStore } from "../documentStore";
import { useGeometryArrival } from "./useGeometryArrival";

function gltfTriangle(binary: boolean): Uint8Array {
  const position = new Uint8Array(new Float32Array([0, 0, 0, 2, 0, 0, 0, 1, 0]).buffer);
  const uri = binary ? undefined : `data:application/octet-stream;base64,${btoa(String.fromCharCode(...position))}`;
  const document = {
    asset: { version: "2.0" }, scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }],
    meshes: [{ name: "Triangle", primitives: [{ attributes: { POSITION: 0 } }] }],
    buffers: [{ byteLength: position.length, uri }],
    bufferViews: [{ buffer: 0, byteLength: position.length }],
    accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: "VEC3" }],
  };
  const json = new TextEncoder().encode(JSON.stringify(document));
  if (!binary) return json;
  const jsonBytes = Math.ceil(json.length / 4) * 4;
  const glb = new Uint8Array(28 + jsonBytes + position.length);
  const view = new DataView(glb.buffer);
  [0x46546c67, 2, glb.length, jsonBytes, 0x4e4f534a].forEach((value, index) => view.setUint32(index * 4, value, true));
  glb.fill(0x20, 20, 20 + jsonBytes);
  glb.set(json, 20);
  view.setUint32(20 + jsonBytes, position.length, true);
  view.setUint32(24 + jsonBytes, 0x004e4942, true);
  glb.set(position, 28 + jsonBytes);
  return glb;
}

function arrivalFor(activeLayer: string) {
  const store = new DocumentStore<null>();
  const layers = ["Default", "Layer 01", "Source Layer"].map(name => ({ name, color: [120, 120, 120] as [number, number, number] }));
  const selectedMeshIdsRef = { current: [] as string[] };
  const log = vi.fn();
  let importGeometry: ReturnType<typeof useGeometryArrival>["handleImportedGeometry"] | undefined;
  function Arrival() {
    importGeometry = useGeometryArrival({
      documentStore: store, activeLayerRef: { current: activeLayer }, layersRef: { current: layers },
      allMeshesNow: () => store.refs.sceneMeshesRef.current,
      sceneMeshesRef: store.refs.sceneMeshesRef, sceneCurvesRef: store.refs.sceneCurvesRef,
      deletedMeshIdsRef: store.refs.deletedMeshIdsRef, selectedMeshIdsRef,
      commit: patch => store.commit(patch, () => null, () => { selectedMeshIdsRef.current = patch.selectedMeshIds ?? []; }),
      lastCreatedIdsRef: { current: [] }, lastCurveRef: { current: null },
      cadAnnotationPick: { current: null }, selectedAnnotationIdRef: { current: null }, selectedLightIdRef: { current: null },
      setSelectedAnnotationId: vi.fn(), setSelectedLightId: vi.fn(), setLayoutMode: vi.fn(), setImportFocus: vi.fn(),
      uniqueCurveName: name => name, tomo3dmLabel: "Rhino", log,
    }).handleImportedGeometry;
    return null;
  }
  renderToStaticMarkup(createElement(Arrival));
  if (!importGeometry) throw Error("Geometry arrival was not mounted.");
  return { importGeometry, store, layers, log };
}

describe("ordinary CAD geometry arrival", () => {
  it.each([
    ["triangle.glb", "Layer 01"], ["triangle.GLTF", "Layer 01"], ["triangle.glb", "Default"],
  ])("keeps the imported %s mesh on %s through project Save and Open", (fileName, activeLayer) => {
    const imported = importCadFileBytes(fileName, gltfTriangle(/\.glb$/i.test(fileName)));
    expect(imported.meshes[0].layer).toBe("Default");
    const { importGeometry, store, layers, log } = arrivalFor(activeLayer);
    importGeometry(imported, fileName);
    const { sceneMeshes: meshes, sceneCurves: curves } = store.getSnapshot();
    expect(meshes).toHaveLength(1);
    expect(meshes[0]).toMatchObject({ layer: activeLayer, positions: imported.meshes[0].positions, indices: [0, 1, 2] });
    expect(log).toHaveBeenCalledWith("result", `Imported 1 mesh(es) and 0 curve(s) into the scene on layer ${activeLayer}.`);
    const reopened = deserializeTomo3DProject(serializeTomo3DProjectStrict({ meshes, curves, layers, activeLayer }));
    expect(reopened.ok && reopened.project.meshes[0].layer).toBe(activeLayer);
    expect(store.hasKernelHistoryAuthority()).toBe(false);
  });

  it("keeps a genuine source layer from an authored CAD import", () => {
    const { meshes } = importCadFileBytes("triangle.glb", gltfTriangle(true));
    const { importGeometry, store } = arrivalFor("Layer 01");
    importGeometry({ meshes: [{ ...meshes[0], layer: "Source Layer" }], curves: [] }, "authored.3dm");
    expect(store.getSnapshot().sceneMeshes[0].layer).toBe("Source Layer");
  });
});
