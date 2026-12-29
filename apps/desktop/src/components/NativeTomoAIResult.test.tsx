import { expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { NativeTomoAIConversation } from "./NativeTomoAIPanel";
import { NativeTomoAIResult } from "./NativeTomoAIResult";
import type { WorkbenchSession, Publication } from "../app/dxfCaseResult";
it("offers exports only for a current committed result and redo only after undo", () => {
  const owner = {},
    session = {
      active: () => owner,
      current: () => ({ documentId: "doc", revision: 2 }),
    } as unknown as WorkbenchSession;
  function render(phase: Publication["phase"], revision = 2) {
    const c = {
      paired: true,
      state: {
        dxfCase: {},
        publication: { owner, phase, documentId: "doc", revision, count: 3 },
      },
    } as unknown as NativeTomoAIConversation;
    return renderToStaticMarkup(
      <NativeTomoAIResult c={c} session={session} inspect={() => {}} zh />,
    );
  }
  expect(render("applied")).toMatch(
    /隐藏原图对照.*已单步提交.*单步撤销.*体检.*IFC4.*3DM/,
  );
  expect(render("undone")).toContain("单步重做");
  expect(render("undone")).not.toContain("IFC4");
  expect(render("redone")).toContain("单步撤销");
  expect(render("applied", 1)).not.toContain("单步撤销");
});
