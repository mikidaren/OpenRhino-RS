import { useState } from "react";
import {
  currentPublication,
  exportResult,
  stepPublication,
  type WorkbenchSession,
} from "../app/dxfCaseResult";
import type { NativeTomoAIConversation } from "./NativeTomoAIPanel";
import { initial } from "../bim/dxfCaseOverlay";

export function NativeTomoAIResult({
  c,
  zh,
  inspect,
  session,
}: {
  c: NativeTomoAIConversation;
  zh: boolean;
  inspect: () => void;
  session: WorkbenchSession;
}) {
  const [pending, set] = useState(false),
    [notice, report] = useState("");
  const p = c.state.publication;
  const t = (en: string, cn: string) => (zh ? cn : en);
  const display = c.state.dxfCase.display ?? initial;
  const [prior, remember] = useState(initial);
  const shown =
    display.opacity > 0 && (display.architecture || display.structure);
  const valid = p && currentPublication(session, p);
  const disabled = pending || c.state.busy;
  async function action(type: "history" | "ifc" | "3dm") {
    if (!p || disabled || !currentPublication(session, p)) return;
    set(true);
    report("");
    try {
      if (type === "history") {
        const next = await stepPublication(session, p);
        if (!next) throw Error();
        c.updatePublication(p, next);
      } else {
        const result = await exportResult(session, type);
        report(result.ok ? result.filename : result.message);
      }
    } catch {
      report(
        t(
          "Document busy or changed. Check the current project.",
          "文档忙或已变化，请核对当前工程。",
        ),
      );
    } finally {
      set(false);
    }
  }
  const undo = p?.phase === "undone";
  return (
    <div
      className="dxf-result"
      style={{ display: "grid", gap: 5, paddingBlock: 6 }}
    >
      {c.paired && (
        <button
          type="button"
          aria-pressed={shown}
          onClick={() => {
            if (shown) remember(display);
            c.editDxfCase({
              display: {
                ...display,
                architecture: !shown && prior.architecture,
                structure: !shown && prior.structure,
                opacity: display.opacity || prior.opacity,
              },
            });
          }}
        >
          {shown
            ? t("Hide drawings", "隐藏原图对照")
            : t("Show drawings", "显示原图对照")}
        </button>
      )}
      {p && (
        <>
          <strong role="status">
            {!valid
              ? t("Document changed", "文档已变化")
              : undo
                ? t("Undone", "已撤销")
                : p.phase === "redone"
                  ? t("Redone", "已重做")
                  : t("Committed in one step", "已单步提交")}{" "}
            · {p.count} {t("roots", "个根构件")}
          </strong>
          {valid && (
            <>
              <button
                disabled={disabled}
                type="button"
                onClick={() => void action("history")}
              >
                {undo ? t("Redo", "单步重做") : t("Undo", "单步撤销")}
              </button>
              {!undo && (
                <>
                  <button disabled={disabled} type="button" onClick={inspect}>
                    {t("BIM tree / Lint", "BIM 树检视 / 体检")}
                  </button>
                  <div className="native-tomoai__modes">
                    <button
                      disabled={disabled}
                      type="button"
                      onClick={() => void action("ifc")}
                    >
                      {t("Export IFC4", "导出 IFC4")}
                    </button>
                    <button
                      disabled={disabled}
                      type="button"
                      onClick={() => void action("3dm")}
                    >
                      {t("Rhino 3DM", "导出 3DM")}
                    </button>
                  </div>
                </>
              )}
            </>
          )}
          {notice && <small role="status">{notice}</small>}
        </>
      )}
    </div>
  );
}
