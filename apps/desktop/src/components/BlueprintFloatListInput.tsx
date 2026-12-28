import { useMemo, useRef, useState } from "react";
import { formatBlueprintLiteralNumber, parseBlueprintFloatList } from "../core/blueprint/literalDraft";
import { isCommandImeKey } from "../rhino/commandPhysicalKeys";

export function BlueprintFloatListInput({ value, label, zh, onCommit }: {
  value: readonly number[];
  label: string;
  zh: boolean;
  onCommit: (next: number[]) => void;
}) {
  const text = useMemo(() => value.map(formatBlueprintLiteralNumber).join("\n"), [value]);
  const [draft, setDraft] = useState<string | null>(null);
  const [invalid, setInvalid] = useState(false);
  const discard = useRef(false);
  const hint = invalid
    ? zh ? "请输入有限数字；原列表未改动。" : "Use finite numbers; the list is unchanged."
    : zh ? "一行一项；Ctrl/⌘+Enter 应用" : "One per line · Ctrl/⌘+Enter applies";
  return (
    <div className="bp-literal-list">
      <textarea
        className="bp-text-input bp-float-list-input"
        aria-label={label}
        aria-invalid={invalid || undefined}
        aria-description={hint}
        title={hint}
        spellCheck={false}
        value={draft ?? text}
        onPointerDown={(e) => e.stopPropagation()}
        onDoubleClick={(e) => e.stopPropagation()}
        onChange={(e) => {
          setDraft(e.currentTarget.value);
          setInvalid(false);
        }}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (isCommandImeKey(e.nativeEvent)) return;
          if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) {
            e.preventDefault();
            discard.current = e.key === "Escape";
            e.currentTarget.blur();
          }
        }}
        onBlur={(e) => {
          const cancelled = discard.current;
          discard.current = false;
          if (!cancelled && draft !== null) {
            const next = parseBlueprintFloatList(e.currentTarget.value);
            if (next === null) { setInvalid(true); return; }
            if (next.length !== value.length || next.some((n, i) => !Object.is(n, value[i]))) onCommit(next);
          }
          setDraft(null);
          setInvalid(false);
        }}
      />
      <span className="bp-literal-list__hint" role="status">{hint}</span>
    </div>
  );
}
