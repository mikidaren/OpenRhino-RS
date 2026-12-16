import { beforeEach, expect, it } from "vitest";
import {
  executeGapFillR67CommandLazy, executeGapFillR68CommandLazy,
  executeGapFillR611CommandLazy, executeWorkflowCommandR69Lazy, isGapFillPackLoaded,
  resetLazyGapFillLoader,
} from "../rhino/lazyGapFillLoader";
import { getWorkflowR69State, resetWorkflowR69State } from "../rhino/workflowCommandsR69";

beforeEach(() => {
  resetLazyGapFillLoader();
  resetWorkflowR69State();
});

it("ordinary commands do not load unrelated optional packs", async () => {
  expect(await executeGapFillR67CommandLazy("box", "", {} as never)).toBe(false);
  expect(await executeGapFillR68CommandLazy("box", "", {} as never)).toBe(false);
  expect(await executeWorkflowCommandR69Lazy("box", "", {})).toBe(false);
  expect(await executeGapFillR611CommandLazy("box", "", {})).toBe(false);
  for (const id of ["r67", "r68", "r69", "r611"] as const) {
    expect(isGapFillPackLoaded(id), id).toBe(false);
  }
});

it("first Workflow request retains ordinary command history and Enter repeat", async () => {
  expect(await executeWorkflowCommandR69Lazy("box", "Width=4", {})).toBe(false);
  expect(isGapFillPackLoaded("r69")).toBe(false);
  const repeated: string[] = [];
  expect(await executeWorkflowCommandR69Lazy("enter", "", { executeRaw: line => repeated.push(line) })).toBe(true);
  expect(repeated).toEqual(["box Width=4"]);
  expect(await executeWorkflowCommandR69Lazy("line", "From=0,0 To=1,1", {})).toBe(false);
  expect(getWorkflowR69State().historyEntries).toEqual(["box Width=4", "enter", "line From=0,0 To=1,1"]);
  expect(getWorkflowR69State().commandsExecuted).toBe(3);
});
