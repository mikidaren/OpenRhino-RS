import { createElement, type SetStateAction } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createImportedDrawingSheetSession } from "../../ai/importedDrawingSheetSession";
import type { CadDrawingBatch } from "../aiDrawingEvidence";
import { DocumentStore } from "../documentStore";
import { EMPTY_GRAPH } from "../constants";
import type { DocSnapshot } from "../types";
import { DEFAULT_RHINO_OPTIONS } from "../../rhino/arch";
import type { CadImportState } from "./exchangePorts";
import { useCadFileRead } from "./useCadFileRead";
import { useCadImportPublication } from "./useCadImportPublication";
import { useDxfExport } from "./useDxfExport";
import { useSketchUpExchange } from "./useSketchUpExchange";
import { createExactAppSessionV2 } from "../exactAppSessionV2";
import { useGeometryArrival } from "./useGeometryArrival";

const ref = <T,>(current: T) => ({current});
const dxfLine = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nWalls\n10\n3\n20\n4\n30\n0\n11\n7\n21\n8\n31\n0\n0\nENDSEC\n0\nEOF\n";
const file = (name: string, text = dxfLine) => new File([text], name);

// These controllers are ordinary React hooks. Render once per host state change,
// and invoke the same callbacks used by App's picker. No parser or store mocks.
function controls<T>(read: () => T): T {
  let current!: T;
  function Host() { current = read(); return null; }
  renderToStaticMarkup(createElement(Host));
  return current;
}

function fixture() {
  const store = new DocumentStore<null>();
  const exactV2 = createExactAppSessionV2(store, false);
  const skpAbortRef = ref<AbortController | null>(null);
  const graphRef = ref(EMPTY_GRAPH);
  const drawingSheetFiles = createImportedDrawingSheetSession(
    () => ({session:store.session, revision:store.revision, marker:store.marker, graph:graphRef.current}),
    async () => null,
  );
  const cadRead = ref<AbortController | null>(null);
  const retainedCadClaim = ref<object | null>(null);
  let modal: CadImportState | null = null;
  const closeCadImport = () => {
    cadRead.current?.abort();
    retainedCadClaim.current = null;
    drawingSheetFiles.cancelPending();
    modal = null;
  };
  const selectedMeshIdsRef = ref<string[]>([]), selectedCurveIdsRef = ref<string[]>([]);
  const layersRef = ref<DocSnapshot["layers"]>([]);
  const lastCreatedIdsRef = ref<string[]>([]);
  const cadAnnotationPick = ref(null);
  const selectedLightIdRef = ref<string | null>("old-light");
  const selectedAnnotationIdRef = ref<string | null>("old-annotation");
  const setImportFocus = vi.fn();
  const rhinoOptionsRef = ref(DEFAULT_RHINO_OPTIONS);
  const commit = vi.fn((patch: Partial<DocSnapshot>) => store.commit(patch, () => null, () => {
    if (patch.selectedMeshIds) selectedMeshIdsRef.current = patch.selectedMeshIds;
    if (patch.selectedCurveIds) selectedCurveIdsRef.current = patch.selectedCurveIds;
    if (patch.layers) layersRef.current = patch.layers;
  }));
  const shared = {
    ...store.refs, documentStore: store, graphRef, cadRead, retainedCadClaim, closeCadImport,
    layersRef, selectedMeshIdsRef, selectedCurveIdsRef, drawingSheetFiles, rhinoOptionsRef,
    annotationsRef: ref([]), groupsRef: ref([]), blockInstancesRef: ref([]),
    lockedMeshIdsRef: ref([]), lockedCurveIdsRef: ref([]),
    aiCadBatch: ref<CadDrawingBatch | null>(null), allMeshesNow: () => store.getSnapshot().sceneMeshes,
    setCadImportModalState(next: SetStateAction<CadImportState | null>) {
      modal = typeof next === "function" ? next(modal) : next;
    },
    lang: "en" as const, log: vi.fn(), commit, automaticSheetReadout: true, isTauri: false,
    retainedDxfEnabled: false, mixedPackedDxfEnabled: false,
  };
  return {
    controls: () => controls(() => {
      const arrival = useGeometryArrival({
        ...shared, lastCreatedIdsRef, cadAnnotationPick, selectedAnnotationIdRef, selectedLightIdRef,
        setImportFocus, setSelectedAnnotationId: vi.fn(), setSelectedLightId: vi.fn(), setLayoutMode: vi.fn(),
        activeLayerRef: ref("Default"), uniqueCurveName: name => name, lastCurveRef: ref(null), tomo3dmLabel: "TOMO exchange",
      });
      return {
        ...useCadFileRead(shared),
        ...useDxfExport({...shared, cadAnnotationPick, activeLayerRef:ref("Default")}),
        ...useSketchUpExchange({
          ...shared, ...arrival, exactV2, skpAbortRef, exactEligible: () => false,
          // Node has no browser Worker; use its actual parser at the transport
          // boundary. The production writer and all host callbacks run unchanged.
          loadSketchUp: async () => ({
            ...(await import("../../cad/readSkp")),
            async readSkp(buffer, signal, options) {
              signal.throwIfAborted();
              const {importSkpBytes} = await import("../../cad/skpExchange");
              return importSkpBytes(new Uint8Array(buffer), options);
            },
          }),
        }),
        ...useCadImportPublication({
          ...shared, ...arrival, cadImportModalState: modal, mixedDxfProof: ref(null),
          packedDxfProofEnabled: false, packedDxfProofSession: ref(null),
        }),
      };
    }),
    store, commit, selectedCurveIdsRef, lastCreatedIdsRef, selectedLightIdRef, selectedAnnotationIdRef,
    setImportFocus, drawingSheetFiles, closeCadImport, modal: () => modal,
  };
}

beforeEach(() => vi.stubGlobal("window", new EventTarget()));
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });

it("parses a file without editing, can cancel, then publishes one undoable edit from the reopened file", async () => {
  const host = fixture();
  const source = file("wall.dxf");
  await host.controls().openCadFile(source);
  expect(host.modal()?.parsedDoc?.entityBreakdown.LINE).toBe(1);
  expect(host.commit).not.toHaveBeenCalled();
  host.closeCadImport();
  expect(host.drawingSheetFiles.reader.currentScope()).toBeNull();
  expect(host.selectedLightIdRef.current).toBe("old-light");

  await host.controls().openCadFile(source);
  await host.controls().handleConfirmCadImport({includeLayers:["Walls"], unitScaleOverride:1, centerToOrigin:false});
  expect(host.commit).toHaveBeenCalledTimes(1);
  expect(host.modal()).toBeNull();
  expect(host.drawingSheetFiles.reader.currentScope()).not.toBeNull();
  const [curve] = host.store.getSnapshot().sceneCurves;
  expect(curve?.layer).toBe("Walls");
  expect(host.selectedCurveIdsRef.current).toEqual([curve?.id]);
  expect(host.lastCreatedIdsRef.current).toEqual([curve?.id]);
  expect(host.selectedLightIdRef.current).toBeNull();
  expect(host.selectedAnnotationIdRef.current).toBeNull();
  expect(host.setImportFocus).toHaveBeenCalledWith({revision:host.store.revision, bounds:{min:[3,4,0], max:[7,8,0]}});
  expect(host.store.undo(() => null, () => {})).toBeTruthy();
  expect(host.store.getSnapshot().sceneCurves).toHaveLength(0);
  expect(host.store.undo(() => null, () => {})).toBeFalsy();
});

it("keeps the newer file's chooser when a superseded read finishes", async () => {
  const host = fixture();
  const old = file("first.dxf");
  const bytes = await old.arrayBuffer();
  let release!: (bytes: ArrayBuffer) => void;
  vi.spyOn(old, "arrayBuffer").mockReturnValue(new Promise(resolve => { release = resolve; }));
  const {openCadFile} = host.controls();
  const pending = openCadFile(old);
  await openCadFile(file("second.dxf"));
  release(bytes);
  await pending;
  expect(host.modal()?.fileName).toBe("second.dxf");
  expect(host.commit).not.toHaveBeenCalled();
});

it("previews a DWG header without offering a DXF document or mutating geometry", async () => {
  const host = fixture();
  await host.controls().openCadFile(file("plan.dwg","AC1027"));
  expect(host.modal()?.dwgInfo?.isDwg).toBe(true);
  expect(host.modal()?.parsedDoc).toBeNull();
  await host.controls().handleConfirmCadImport({});
  expect(host.commit).not.toHaveBeenCalled();
  expect(host.setImportFocus).not.toHaveBeenCalled();
});

it("exports CAD selection as a real SKP and reopens it in a fresh host before exporting DXF", async () => {
  const original = fixture();
  await original.controls().openCadFile(file("source.dxf"));
  await original.controls().handleConfirmCadImport({unitScaleOverride:1, centerToOrigin:false});

  const downloads: Blob[] = [];
  const anchor = {href:"", download:"", click:vi.fn()};
  vi.stubGlobal("document", {createElement: () => anchor});
  vi.spyOn(URL,"createObjectURL").mockImplementation(blob => {
    if (!(blob instanceof Blob)) throw new Error("Expected a downloadable file.");
    downloads.push(blob);
    return "blob:exchange-test";
  });
  vi.spyOn(URL,"revokeObjectURL").mockImplementation(() => {});
  await original.controls().handleExportSkp({format:"vff", selectedOnly:true});
  expect(anchor.download).toBe("tomo3d-export.skp");
  expect(downloads[0]?.size).toBeGreaterThan(100);

  const reopened = fixture();
  await reopened.controls().openSkpFile(new File(downloads, "round-trip.skp"));
  expect(reopened.commit).toHaveBeenCalledTimes(1);
  const [curve] = reopened.store.getSnapshot().sceneCurves;
  expect(curve?.layer).toBe("Walls");
  expect(curve?.points.map(p => [p.x,p.y,p.z])).toEqual([
    [expect.closeTo(3),expect.closeTo(4),expect.closeTo(0)],
    [expect.closeTo(7),expect.closeTo(8),expect.closeTo(0)],
  ]);
  expect(reopened.lastCreatedIdsRef.current).toEqual([curve?.id]);
  await reopened.controls().handleExportCad(true);
  expect(anchor.download).toBe("tomo3d-export.dxf");
  expect(anchor.click).toHaveBeenCalledTimes(2);
  const {parseDxfText} = await import("../../cad/tomoCad");
  const dxf = parseDxfText(await downloads[1]!.text());
  expect(dxf.entityCount).toBeGreaterThan(0);
  expect(dxf.layers.map(l => l.name)).toContain("Walls");
});
