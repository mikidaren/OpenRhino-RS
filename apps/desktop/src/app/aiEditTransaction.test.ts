import { expect, it, vi } from "vitest";
import { createAiEditTransaction } from "./aiEditTransaction";
import { DocumentStore } from "./documentStore";
import { makeBox } from "../core/geometry/meshBuilders";
import type { TriMeshData } from "../types/blueprint";

type ScenePatch = { sceneMeshes: TriMeshData[] };

function scenario() {
  const store = new DocumentStore<null>();
  const sceneMeshes = [0, 3, 6].map((x, i) => ({
    // Legacy history stores JSON, which canonicalizes negative zero in normals.
    ...JSON.parse(JSON.stringify(makeBox(1, 1, 1, { x, y: 0, z: 0.5 }))) as ReturnType<typeof makeBox>,
    id: ["a", "b", "c"][i],
    name: "same-name",
  }));
  store.commit({ sceneMeshes }, () => null, () => {}, "update");
  const state = { selected: ["b"], unavailable: new Set<string>() };
  const commit = vi.fn((patch: ScenePatch) => store.commit(patch, () => null, () => {}));
  const tx = createAiEditTransaction({
    readBinding: () => {
      const byId = store.getSnapshot().sceneMeshes;
      if (!state.selected.every(id => !state.unavailable.has(id) && byId.filter(m => m.id === id).length === 1)) return null;
      return { session: store.session, revision: store.revision, targetIds: state.selected };
    },
    readDraft: () => ({ sceneMeshes: store.getSnapshot().sceneMeshes }),
    commit,
  });
  const stage = ({ sceneMeshes }: ScenePatch, targets: readonly string[]) => {
    for (const mesh of sceneMeshes.filter(m => targets.includes(m.id))) {
      for (const p of [...mesh.positions, ...mesh.edges]) { p[0] += 5; p[2] += 0.25; }
    }
    return { preview: "Move selected 5 m east and 250 mm up", patch: { sceneMeshes } };
  };
  const prepare = () => tx.begin()!.prepare(stage);
  return { store, tx, state, prepare, stage, commit };
}

it("previews two steps, publishes one patch for the exact ID, and undoes/redoes in one step", () => {
  const { store, tx, prepare, commit } = scenario();
  const original = structuredClone(store.getSnapshot().sceneMeshes);
  const revision = store.revision;
  const plan = prepare();
  if (!plan.ok) throw Error(plan.reason);
  expect(plan.preview).toContain("250 mm");
  expect(store.getSnapshot().sceneMeshes).toEqual(original);
  expect(store.revision).toBe(revision);
  expect(commit).not.toHaveBeenCalled();
  expect(tx.confirm({ ...plan.ticket })).toEqual({ ok: false, reason: "unknown-ticket" });
  expect(tx.confirm(plan.ticket)).toEqual({ ok: true });
  expect(tx.confirm(plan.ticket)).toEqual({ ok: false, reason: "unknown-ticket" });
  expect(commit).toHaveBeenCalledTimes(1);
  expect(store.revision).toBe(revision + 1);
  const moved = store.getSnapshot().sceneMeshes;
  expect(moved[0]).toEqual(original[0]);
  expect(moved[2]).toEqual(original[2]);
  expect(moved[1]!.positions).toEqual(original[1]!.positions.map(([x, y, z]) => [x + 5, y, z + 0.25]));
  expect(store.undo(() => null, () => {})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual(original);
  expect(store.undo(() => null, () => {})).toBe(false);
  expect(store.redo(() => null, () => {})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual(moved);
});

it.each(["selection", "locked", "revision", "reopened"])("rejects a confirmed preview after %s changes", kind => {
  const { store, tx, prepare, state, commit } = scenario();
  const plan = prepare();
  if (!plan.ok) throw Error(plan.reason);
  const { sceneMeshes, sceneCurves } = store.getSnapshot();
  if (kind === "selection") state.selected = ["a"];
  if (kind === "locked") state.unavailable.add("b");
  if (kind === "revision") store.commit({}, () => null, () => {});
  if (kind === "reopened") store.commit({ exactRegistry: null, sceneMeshes, sceneCurves }, () => null, () => {}, "replace");
  const revision = store.revision;
  expect(tx.confirm(plan.ticket)).toEqual({ ok: false, reason: "stale" });
  expect(tx.confirm(plan.ticket)).toEqual({ ok: false, reason: "unknown-ticket" });
  expect(commit).not.toHaveBeenCalled();
  expect(store.revision).toBe(revision);
});

it("aborts a whole draft when a later step refuses or throws", () => {
  const { store, tx, commit } = scenario();
  const original = structuredClone(store.getSnapshot().sceneMeshes);
  const revision = store.revision;
  for (const error of [false, true]) {
    const result = tx.begin()!.prepare(draft => {
      draft.sceneMeshes[1]!.positions[0]![0] += 5;
      if (error) throw Error("second step failed");
      return null;
    });
    expect(result).toEqual({ ok: false, reason: "stage-failed" });
  }
  expect(commit).not.toHaveBeenCalled();
  expect(store.getSnapshot().sceneMeshes).toEqual(original);
  expect(store.revision).toBe(revision);
});

it("invalidates old attempts on a new prompt and revokes previews on cancel", () => {
  const { tx, prepare, stage, commit } = scenario();
  const old = tx.begin()!;
  const plan = prepare();
  if (!plan.ok) throw Error(plan.reason);
  expect(old.prepare(stage)).toEqual({ ok: false, reason: "stale" });
  tx.invalidate();
  expect(tx.confirm(plan.ticket)).toEqual({ ok: false, reason: "unknown-ticket" });
  expect(commit).not.toHaveBeenCalled();
});

it("holds the reviewed patch privately even if staging code retains the draft", () => {
  const { tx, stage, store } = scenario();
  let leaked: ReturnType<typeof stage>["patch"] | undefined;
  const plan = tx.begin()!.prepare((draft, targets) => {
    const result = stage(draft, targets);
    leaked = result.patch;
    return result;
  });
  if (!plan.ok) throw Error(plan.reason);
  const expected = structuredClone(leaked!.sceneMeshes);
  leaked!.sceneMeshes[1]!.positions[0]![0] += 999;
  expect(tx.confirm(plan.ticket)).toEqual({ ok: true });
  expect(store.getSnapshot().sceneMeshes).toEqual(expected);
});

it("does not prepare an empty or duplicate target selection", () => {
  const { tx, state } = scenario();
  state.selected = [];
  expect(tx.begin()).toBeNull();
  state.selected = ["b", "b"];
  expect(tx.begin()).toBeNull();
});

it("spends the ticket when the commit refuses or throws, never retrying automatically", () => {
  const { tx, prepare, commit } = scenario();
  commit.mockReturnValueOnce(false).mockImplementationOnce(() => { throw Error("publish interrupted"); });
  const p = prepare();
  if (!p.ok) throw Error(p.reason);
  expect(tx.confirm(p.ticket)).toEqual({ ok: false, reason: "commit-rejected" });
  expect(tx.confirm(p.ticket)).toEqual({ ok: false, reason: "unknown-ticket" });
  const q = prepare();
  if (!q.ok) throw Error(q.reason);
  expect(() => tx.confirm(q.ticket)).toThrow("publish interrupted");
  expect(tx.confirm(q.ticket)).toEqual({ ok: false, reason: "unknown-ticket" });
  expect(commit).toHaveBeenCalledTimes(2);
});

it("does not issue a confirmation ticket when the document changes while staging", () => {
  const { tx, stage, store, commit } = scenario();
  const plan = tx.begin()!.prepare((draft, targets) => {
    store.commit({}, () => null, () => {}, "update");
    return stage(draft, targets);
  });
  expect(plan).toEqual({ ok: false, reason: "stale" });
  expect(commit).not.toHaveBeenCalled();
});
