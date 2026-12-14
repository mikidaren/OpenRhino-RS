import { beforeEach, expect, it, vi } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { ExactDocumentRegistry } from "./exactDocument";
import { createExactRequests, previewSlot, type ExactScope } from "./exactRequest";
import { exportExactStep } from "./exactStep";
import type { CanonicalBody } from "../../api/canonicalKernel";

const { solve, download, native } = vi.hoisted(() => ({ solve: vi.fn(), download: vi.fn(), native: vi.fn() }));
vi.mock("../../api/canonicalKernel", () => ({ runCanonical: solve }));
vi.mock("../../core/geometry/cadIo", () => ({ downloadText: download }));
vi.mock("../../api/bridge", () => ({ isTauriRuntime: native }));

declare const __EXACT_STEP__: boolean;
const cmd = "ExactExportSTEP";
const ok = { protocolVersion: 1, unit: "m", ok: true, shellId: "b", step: "step payload" };
beforeEach(() => {
  vi.resetAllMocks();
  solve.mockResolvedValue(ok);
});

function fixture(ids = ["a", "b"]) {
  const registry = ExactDocumentRegistry.from(ids.map(shellId => ({
    shellId, volume: 6, triangleFaceIds: Array(12).fill(shellId + "/top"),
    archive: { version: "canonical" as const, body: {
      format: "tomo.brep/1", shell: { id: shellId }, placement: { origin: { x: 0, y: 0, z: 0 } },
    } as CanonicalBody },
  })));
  const state: ExactScope = {
    session: {}, revision: 4, mode: "extend", registry,
    meshes: ids.map((id, x) => ({ ...makeBox(1, 2, 3, { x, y: 0, z: 0 }), id, layer: "L" })),
    curves: [], selection: ["b"], curveSelection: [], face: null,
    layers: [{ name: "L", color: [0, 0, 0] }], activeLayer: "L",
    hidden: [], locked: [], deleted: [], hiddenCurves: [], lockedCurves: [], busy: false, mixed: false, extras: false,
  };
  const host = { read: () => state, commit: vi.fn(), log: vi.fn() };
  const slot = previewSlot(vi.fn());
  return { state, host, slot, run: (text = cmd) => exportExactStep(text, host, slot) };
}

it("exports only the selected graph, never its mesh or sibling", async () => {
  const { state, host, slot, run } = fixture();
  await run();
  expect(solve).toHaveBeenCalledTimes(1);
  const req = solve.mock.calls[0][0];
  expect(req.body).toBe(state.registry!.get("b")!.archive.body);
  expect(req).toEqual({ protocolVersion: 1, unit: "m", op: "exportPlanarStep", body: req.body });
  expect(download).toHaveBeenCalledWith("TOMO3D-Solid-ref-e70c2de5.step", ok.step, "model/step");
  expect(host.log).toHaveBeenCalledWith("result",expect.stringContaining(download.mock.calls[0][0]));
  expect(slot.occupied()).toBe(false);
  expect(host.commit).not.toHaveBeenCalled();
});

it("does not displace an active preview", async () => {
  const { host, slot, run } = fixture();
  const preview = slot.start(() => true, vi.fn());
  await run();
  expect(host.log).toHaveBeenCalledWith("error", expect.stringContaining("finish or cancel"));
  expect(preview.live()).toBe(true);
  expect(solve).not.toHaveBeenCalled();
});

const invalid = [
  { mixed: true }, { busy: true }, { face: {} }, { locked: ["b"] }, { hidden: ["b"] }, { deleted: ["b"] },
  { layers: [{ name: "L", layerHidden: true }] }, { layers: [{ name: "L", layerLocked: true }] },
  { selection: [] }, { selection: ["a", "b"] }, { selection: ["missing"] }, { curveSelection: ["curve"] }, { registry: null },
];
it.each(invalid)("rejects before kernel dispatch: %j", async patch => {
  const { state, host, run } = fixture();
  Object.assign(state, patch);
  await run();
  expect(solve).not.toHaveBeenCalled();
  expect(host.log).toHaveBeenCalledWith("error", expect.stringContaining("select one"));
});

it("refuses native calls and paths", async () => {
  const { run } = fixture();
  await run(cmd + " file=out.stp");
  native.mockReturnValue(true);
  await run();
  expect(solve).not.toHaveBeenCalled();
});

it.each(["Esc", "Open", "revision", "reselect", "layer", "superseded"])("drops a late reply after %s", async change => {
  const { host, slot, state, run } = fixture();
  let finish!: () => void;
  solve.mockImplementation(() => new Promise(resolve => { finish = () => resolve(ok); }));
  const pending = run();
  await vi.waitFor(() => expect(solve).toHaveBeenCalledOnce());
  if (change === "Esc") slot.cancel();
  if (change === "Open") state.session = {};
  if (change === "revision") state.revision++;
  if (change === "reselect") state.selection = ["b"];
  if (change === "layer") state.layers[0]!.layerLocked = { meshIds: [], curveIds: [] };
  const newer = change === "superseded" ? slot.start(() => true, vi.fn()) : null;
  finish();
  await pending;
  expect(solve.mock.calls[0][1].aborted).toBe(true);
  expect(download).not.toHaveBeenCalled();
  expect(host.log).not.toHaveBeenCalled();
  expect(host.commit).not.toHaveBeenCalled();
  if (newer) expect(newer.live()).toBe(true);
});

it.each([{ ...ok, shellId: "a" }, { ok: false, error: "invalidRequest" }])("rejects invalid replies", async reply => {
  const { host, run } = fixture();
  solve.mockResolvedValue(reply);
  await run();
  expect(download).not.toHaveBeenCalled();
  expect(host.log).toHaveBeenCalledWith("error", expect.stringContaining(cmd));
});

it("does not claim ordinary ExportSTEP, or publish without both opt-in flags", async () => {
  const { host } = fixture();
  const requests = createExactRequests(vi.fn());
  expect(requests.dispatch("ExportSTEP", host)).toBeUndefined();
  const result = requests.dispatch(cmd, host);
  if (__EXACT_STEP__) {
    await result;
    expect(download).toHaveBeenCalledOnce();
    download.mockClear();
    solve.mockResolvedValue({ ok: false, error: "invalidRequest" });
    await requests.dispatch(cmd, host);
    expect(host.log).toHaveBeenCalledWith("error", "ExactExportSTEP: invalidRequest");
    expect(download).not.toHaveBeenCalled();
    expect(host.commit).not.toHaveBeenCalled();
  } else {
    expect(result).toBeUndefined();
    expect(solve).not.toHaveBeenCalled();
  }
});

it("keeps the original single-solid name", async () => {
  await fixture(["b"]).run();
  expect(download).toHaveBeenCalledWith("TOMO3D.step", ok.step, "model/step");
});

it("uses the trusted shell suffix, not mesh order, on multi-solid downloads", async () => {
  for (const id of ["body_0123abcd", "body_1a2b3c4d"]) {
    const ids = [id,"body_d9c8ab12"];
    for (const order of [ids, [...ids].reverse()]) {
      const { state, run } = fixture(order);
      state.selection = [id];
      solve.mockResolvedValue({ ...ok, shellId: id });
      await run();
      expect(download).toHaveBeenLastCalledWith("TOMO3D-Solid-"+id.slice(5)+".step", ok.step, "model/step");
    }
  }
});

it("never emits arbitrary shell text or path syntax; resolves a real short-hash collision", async () => {
  const ids = ["costarring", "liquid", "body_1234abcd../secret:CON", "private-session-123"];
  for (const order of [ids, [...ids].reverse()]) {
    const { state, run } = fixture(order);
    // Rebuild ownership as on a fresh read, then pick in the opposite order.
    state.registry = ExactDocumentRegistry.from(JSON.parse(JSON.stringify(
      order.map(id=>state.registry!.get(id)),
    )));
    for (const id of order) {
      state.selection = [id];
      solve.mockResolvedValue({ ...ok, shellId: id });
      await run();
    }
  }
  const names = download.mock.calls.map(call=>call[0]);
  expect(names).toHaveLength(8);
  expect(names.slice(4).reverse()).toEqual(names.slice(0,4));
  expect(new Set(names).size).toBe(4);
  expect(names.slice(0,2)).toEqual(["TOMO3D-Solid-ref-5e4daa9d-1.step","TOMO3D-Solid-ref-5e4daa9d-2.step"]);
  for (const name of names) expect(name).toMatch(/^TOMO3D-Solid-ref-[a-f0-9]{8}(-[12])?[.]step$/);
});
