import { it, expect, vi } from "vitest";
import {
  currentPublication,
  stepPublication,
  type Publication,
  type WorkbenchSession,
} from "./dxfCaseResult";
function setup() {
  let revision = 2;
  const execute = vi.fn(async () => ({
    kind: "published",
    revision: ++revision,
  }));
  const owner = { controller: { execute, canSave: () => true } };
  const session = {
    active: () => owner,
    current: () => ({ documentId: "a", revision }),
  } as unknown as WorkbenchSession;
  const p: Publication = {
    documentId: "a",
    owner,
    revision,
    count: 3,
    phase: "applied",
  };
  return { p, session, execute };
}
it("runs one pinned history command and requires the fresh receipt for redo", async () => {
  const { p, session, execute } = setup();
  const undo = await stepPublication(session, p);
  expect(undo).toMatchObject({ phase: "undone", revision: 3, count: 3 });
  expect(currentPublication(session, p)).toBe(false);
  expect(await stepPublication(session, p)).toBeUndefined();
  expect(await stepPublication(session, undo!)).toMatchObject({
    phase: "redone",
    revision: 4,
  });
  expect(execute.mock.calls).toEqual([
    [{ documentId: "a", revision: 2 }, { type: "undo" }],
    [{ documentId: "a", revision: 3 }, { type: "redo" }],
  ]);
});
it("rejects a reopened document at the same revision and unrelated later edits", async () => {
  const { p, session, execute } = setup();
  for (const stale of [
    { ...p, owner: {} },
    { ...p, revision: 1 },
    { ...p, documentId: "b" },
  ])
    expect(await stepPublication(session, stale)).toBeUndefined();
  expect(execute).not.toHaveBeenCalled();
});
