import { useRef, useState } from "react";

const PAGE = 10;

/** Keep long GH imports out of the command history DOM until requested. */
export function ImportWarnings({ warnings, zh }: { warnings: readonly string[]; zh: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [start, setStart] = useState<number | null>(null);
  const title = zh ? "导入警告" : "Import warnings";
  const count = warnings.length;
  return (
    <>
      {" "}
      <button type="button" className="bp-btn" aria-haspopup="dialog" style={{ padding: "0 5px" }}
        onClick={() => { setStart(0); dialog.current?.showModal(); }}>
        {zh ? "查看全部警告" : "All warnings"} ({count})
      </button>
      <dialog ref={dialog} aria-label={title} onClose={() => setStart(null)}
        onKeyDown={e => e.stopPropagation()}
        style={{ width: "min(640px, 85vw)", background: "var(--bg-2)", color: "var(--text-0)",
          border: "1px solid var(--line-strong)", borderRadius: 8, padding: 14, margin: "auto" }}>
        {start !== null && (
          <>
            <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <strong>{title}</strong>
              <span aria-live="polite">{start + 1}–{Math.min(count, start + PAGE)} / {count}</span>
              <button type="button" className="bp-btn" disabled={!start}
                onClick={() => setStart(start - PAGE)}>{zh ? "上一页" : "Previous"}</button>
              <button type="button" className="bp-btn" disabled={start + PAGE >= count}
                onClick={() => setStart(start + PAGE)}>{zh ? "下一页" : "Next"}</button>
              <button type="button" className="bp-btn" onClick={() => dialog.current?.close()}>
                {zh ? "关闭" : "Close"}
              </button>
            </div>
            <ol key={start} start={start + 1} style={{ overflow: "auto", maxHeight: "60vh", paddingLeft: 36,
              whiteSpace: "normal", overflowWrap: "anywhere", lineHeight: 1.5, userSelect: "text" }}>
              {warnings.slice(start, start + PAGE).map((w, i) => <li key={i}>{w}</li>)}
            </ol>
          </>
        )}
      </dialog>
    </>
  );
}
