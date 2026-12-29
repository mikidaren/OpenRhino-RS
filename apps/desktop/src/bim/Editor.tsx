import { useEffect, useState } from "react";
import { exportExactExchangeV2 } from "../app/exactExchangeV2";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { BimProps } from "./Tree";
import type { buildIndex, Item } from "./index";
import { assignments, ifcName, storeys, types } from "./assignments";

export function Editor({
  editor,
  view,
  index,
  selected,
  select,
  zh,
}: {
  editor: NonNullable<BimProps["editor"]>;
  view: KernelReadProjectionV2;
  index: ReturnType<typeof buildIndex>;
  selected: readonly string[];
  select?: (items: Item[]) => void;
  zh: boolean;
}) {
  const t = (en: string, cn: string) => (zh ? cn : en);
  const [cls, choose] = useState(""),
    [kind, setKind] = useState(""),
    [floor, setFloor] = useState("");
  const [busy, lock] = useState(false),
    [notice, report] = useState("");
  useEffect(() => {
    choose("");
    setKind("");
    setFloor("");
    report("");
    lock(false);
  }, [editor.owner]);
  const graph = view.documentGraph;
  const items = selected.flatMap((id) => index.items.get(id) ?? []);
  const other = index.levels.flatMap((l) => l.groups.get("Other") ?? []);
  const levels = storeys(editor.original);
  const { session, source } = editor;
  async function run(save: boolean) {
    if (busy) return;
    lock(true);
    report("");
    try {
      if (save) {
        if(session.active()!==editor.owner)throw Error(t("Document changed", "文档已切换"));
        const options = { format: "ifc" as const, bimSources: source };
        const result = await exportExactExchangeV2(
          session,
          options,
          "BIM",
          (name, bytes, mime) => {
            const url = URL.createObjectURL(
              new Blob([new Uint8Array(bytes)], { type: mime }),
            );
            const el = document.createElement("a");
            el.href = url;
            el.download = name;
            el.click();
            setTimeout(() => URL.revokeObjectURL(url), 30000);
          },
        );
        if (session.active() !== editor.owner) return;
        report(result.ok ? result.filename : result.message);
      } else if (graph?.status === "ready") {
        const owner = session.active();
        if (!owner || owner !== editor.owner || !owner.controller.canSave())
          throw Error(t("Document busy", "文档忙"));
        const rows = assignments(items, graph.ifc, cls, kind, floor);
        const result = await owner.controller.execute(
          { documentId: view.documentId, revision: view.revision },
          { type: "document_edit", edit: { kind: "ifc", edit: rows } },
        );
        if (session.active() !== editor.owner) return;
        if (result.kind === "published" || result.kind === "unchanged") {
          report(
            result.kind === "published"
              ? t("Updated ", "已更新 ") + rows.length
              : t("Unchanged", "无更改"),
          );
          choose("");
          setKind("");
          setFloor("");
        } else
          report(
            (result.kind === "rejected" && result.message) ||
              t("Edit rejected", "未能提交"),
          );
      }
    } catch (e) {
      if (session.active() === editor.owner) report(String(e));
    } finally {
      if (session.active() === editor.owner) lock(false);
    }
  }
  return (
    <div className="bim-edit">
      <div className="bim-row">
        <button type="button" disabled={busy} onClick={() => run(true)}>
          {t("Export IFC4", "导出 IFC4")}
        </button>
        {other.length > 0 && (
          <button type="button" disabled={busy} onClick={() => select?.(other)}>
            {t("Select other", "选未分类")} · {other.length}
          </button>
        )}
      </div>
      {items.length > 0 && graph?.status === "ready" && (
        <fieldset disabled={busy}>
          <legend>
            {t("Edit", "修正")} · {items.length}
          </legend>
          {levels.size > 0 && (
            <select
              aria-label="Storey"
              value={floor}
              onChange={(e) => setFloor(e.target.value)}
            >
              <option value="">{t("Keep storey", "保留楼层")}</option>
              {[...levels.values()].map((l) => (
                <option key={l.key} value={l.key}>
                  {l.name} · {l.elevation ?? "—"} m
                </option>
              ))}
            </select>
          )}
          <select
            aria-label="IFC class"
            value={cls}
            onChange={(e) => {
              choose(e.target.value);
              setKind("");
            }}
          >
            <option value="">{t("Keep class", "保留类别")}</option>
            {Object.keys(types).map((c) => (
              <option value={c} key={c}>
                {ifcName(c)}
              </option>
            ))}
          </select>
          {cls && (
            <select
              aria-label="PredefinedType"
              value={kind}
              onChange={(e) => setKind(e.target.value)}
            >
              <option value="">PredefinedType —</option>
              {[
                "NOTDEFINED",
                ...types[cls as keyof typeof types].split(" ").filter(Boolean),
              ].map((k) => (
                <option key={k}>{k}</option>
              ))}
            </select>
          )}
          <div className="bim-row">
            <button
              type="button"
              onClick={() => {
                choose("slab");
                setKind("LANDING");
              }}
            >
              {t("Landing", "休息平台")}
            </button>
            <button
              type="button"
              disabled={
                (!cls && !floor) ||
                items.length !== selected.length ||
                items.some((i) => i.locked)
              }
              onClick={() => run(false)}
            >
              {t("Apply", "提交")}
            </button>
          </div>
        </fieldset>
      )}
      {(busy || notice) && <small role="status">{busy ? "…" : notice}</small>}
    </div>
  );
}
