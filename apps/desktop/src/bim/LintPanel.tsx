import { useMemo, useState } from "react";
import { checks, lint } from "./lint";
import type { Item } from "./index";
import type { SourceLint } from "./sources";
export function LintPanel({
  items,
  zh,
  reports,
  locate,
  restore,
}: {
  items: Item[];
  zh: boolean;
  reports?: SourceLint[];
  locate: (i: Item, edit: boolean) => void;
  restore: () => void;
}) {
  const issues = useMemo(() => lint(Array.isArray(items) ? items : []), [items]);
  const count = [...(issues instanceof Map ? issues : new Map()).values()].reduce(
    (a, b) => a + (Array.isArray(b) ? b.length : 0),
    0,
  );
  const [limit, more] = useState(32);
  const safeReports = Array.isArray(reports) ? reports : [];
  return (
    <div className="bim-lint">
      <div className="bim-row">
        <strong>
          {zh ? "当前问题" : "Live issues"} · {count}
        </strong>
        <button type="button" onClick={() => restore?.()}>
          {zh ? "显示全部" : "Show all"}
        </button>
      </div>
      {[...(issues instanceof Map ? issues : new Map())].map(([key, list]) => {
        const safeList = Array.isArray(list) ? list : [];
        const labels = Object.prototype.hasOwnProperty.call(checks, key)
          ? (checks as Record<string, string[]>)[key]
          : undefined;
        return (
          <details key={String(key)} open>
            <summary>
              {(labels ? labels[zh ? 1 : 0] : String(key))} · {safeList.length}
            </summary>
            {safeList.slice(0, limit).map((i, n) => (
              <div className="bim-row" key={n}>
                <button
                  type="button"
                  className="bim-label"
                  title={(i?.floor?.name ?? "") + " / " + (i?.name ?? "")}
                  onClick={() => locate?.(i as Item, false)}
                >
                  {i?.name ?? ""}
                </button>
                <button
                  type="button"
                  disabled={!!i?.locked}
                  onClick={() => locate?.(i as Item, true)}
                >
                  {zh ? "前往修正" : "Edit"}
                </button>
              </div>
            ))}
            {safeList.length > limit && (
              <button type="button" onClick={() => more(limit + 32)}>
                +32
              </button>
            )}
          </details>
        );
      })}
      {safeReports.map((r, k) => (
        <details key={k}>
          <summary>
            {zh ? "源文件" : "Source"} {k + 1} · {r?.status} ({r?.count})
          </summary>
          {Array.isArray(r?.issues) &&
            r.issues.map((i, n) => (
              <p key={n}>
                #{i?.row ?? "—"} · {i?.code} · {i?.message}
              </p>
            ))}
        </details>
      ))}
    </div>
  );
}