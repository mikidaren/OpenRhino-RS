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
  const issues = useMemo(() => lint(items), [items]),
    count = [...issues.values()].reduce((a, b) => a + b.length, 0);
  const [limit, more] = useState(32);
  return (
    <div className="bim-lint">
      <div className="bim-row">
        <strong>
          {zh ? "当前问题" : "Live issues"} · {count}
        </strong>
        <button type="button" onClick={restore}>
          {zh ? "显示全部" : "Show all"}
        </button>
      </div>
      {[...issues].map(([key, list]) => (
        <details key={key} open>
          <summary>
            {checks[key][zh ? 1 : 0]} · {list.length}
          </summary>
          {list.slice(0, limit).map((i) => (
            <div className="bim-row" key={i.id}>
              <button
                type="button"
                className="bim-label"
                title={i.floor.name + " / " + i.name}
                onClick={() => locate(i, false)}
              >
                {i.name}
              </button>
              <button
                type="button"
                disabled={i.locked}
                onClick={() => locate(i, true)}
              >
                {zh ? "前往修正" : "Edit"}
              </button>
            </div>
          ))}
          {list.length > limit && (
            <button type="button" onClick={() => more(limit + 32)}>
              +32
            </button>
          )}
        </details>
      ))}
      {reports?.map((r, k) => (
        <details key={k}>
          <summary>
            {zh ? "源文件" : "Source"} {k + 1} · {r.status} ({r.count})
          </summary>
          {r.issues.map((i, n) => (
            <p key={n}>
              #{i.row ?? "—"} · {i.code} · {i.message}
            </p>
          ))}
        </details>
      ))}
    </div>
  );
}
