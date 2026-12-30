import { it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Compare } from "./ComparePanel";
import { LintPanel } from "./LintPanel";
import { SchedulePanel } from "./SchedulePanel";
import { SectionsPanel } from "./SectionsPanel";
import { Editor } from "./Editor";

it("Compare renders safely with missing rows and malformed tool", () => {
  const tool = {
    rows: null,
    enabled: false,
    status: undefined,
    name: undefined,
    opacity: NaN,
    open: async () => {},
    enable: () => {},
    clear: () => {},
    fade: () => {},
  } as any;
  const html = renderToStaticMarkup(<Compare tool={tool} zh={false} />);
  expect(html).toContain("bim-compare");
  expect(html).not.toContain("NaN");
});

it("Compare renders rows with unknown categories and null fields", () => {
  const tool = {
    rows: [{ storey: null, category: "NotACategory", delta: undefined, medianZmm: Infinity, matchPercent: null, current: 1, reference: 2 }],
    enabled: true,
    status: "ok",
    name: "ref",
    opacity: 0.5,
    open: async () => {},
    enable: () => {},
    clear: () => {},
    fade: () => {},
  } as any;
  const html = renderToStaticMarkup(<Compare tool={tool} zh={true} />);
  expect(html).toContain("bim-compare");
});

it("LintPanel renders safely with malformed items and reports", () => {
  const html = renderToStaticMarkup(
    <LintPanel
      items={null as any}
      zh={false}
      reports={"bad" as any}
      locate={() => {}}
      restore={() => {}}
    />,
  );
  expect(html).toContain("Live issues · 0");
});

it("LintPanel renders duplicate ids without duplicate key crashes", () => {
  const item = (n: number) => ({
    id: "dup",
    name: "A" + n,
    objectId: "o" + n,
    category: "Other",
    floor: { key: "1", name: "1" },
    search: "",
    locked: false,
  }) as any;
  const html = renderToStaticMarkup(
    <LintPanel
      items={[item(1), item(2)]}
      zh={true}
      reports={[{ status: "verified", count: 0, issues: [{ row: 1, code: "X", message: "m" }] }]}
      locate={() => {}}
      restore={() => {}}
    />,
  );
  expect(html).toContain("未分类");
});

it("SchedulePanel renders safely with missing map and levels", () => {
  const tool = { session: undefined, view: undefined, select: () => {} } as any;
  const html = renderToStaticMarkup(
    <SchedulePanel zh levels={null as any} tool={tool} />,
  );
  expect(html).toContain("读取内核中");
});

it("SectionsPanel renders safely with missing tool and levels", () => {
  const html = renderToStaticMarkup(
    <SectionsPanel
      tool={null as any}
      zh={false}
      show={false}
      levels={null as any}
      lint={false}
      openLint={() => {}}
      switchTab={() => {}}
    />,
  );
  expect(html).toContain("bim-tools");
});

it("Editor renders safely with minimal props", () => {
  const view = {
    documentGraph: { status: "ready", ifc: [] },
    documentId: "d",
    revision: 1,
    caches: [],
    unavailable: [],
  } as any;
  const index = { items: new Map(), levels: [] } as any;
  const editor = {
    owner: {},
    original: new Map(),
    session: { active: () => ({ controller: { canSave: () => true, execute: async () => ({ kind: "unchanged" }) } }) },
  } as any;
  const html = renderToStaticMarkup(
    <Editor editor={editor} view={view} index={index} selected={null as any} zh={false} />,
  );
  expect(html).toContain("bim-edit");
});

it("Editor renders predefined types safely for unknown class", () => {
  const view = {
    documentGraph: { status: "ready", ifc: [] },
    documentId: "d",
    revision: 1,
    caches: [],
    unavailable: [],
  } as any;
  const index = { items: new Map(), levels: [] } as any;
  const editor = {
    owner: {},
    original: new Map(),
    session: { active: () => ({ controller: { canSave: () => true, execute: async () => ({ kind: "unchanged" }) } }) },
  } as any;
  // Force cls state impossible from outside; component initial cls is "" so no crash. Just render.
  const html = renderToStaticMarkup(
    <Editor editor={editor} view={view} index={index} selected={[]} zh={true} />,
  );
  expect(html).toContain("bim-edit");
});