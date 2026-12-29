import { useMemo, useRef, useState } from "react";
import { formatBlueprintLiteralNumber, parseBlueprintBoolList, parseBlueprintFloatList } from "../core/blueprint/literalDraft";
import { isCommandImeKey } from "../rhino/commandPhysicalKeys";

type ListInputProps<T> = {
  value: readonly T[];
  label: string;
  zh: boolean;
  onCommit: (next: T[]) => void;
};

export function BlueprintFloatListInput(props: ListInputProps<number>) {
  return <BlueprintLiteralListInput {...props} format={formatBlueprintLiteralNumber} parse={parseBlueprintFloatList}
    invalidHint={props.zh ? "请输入有限数字；原列表未改动。" : "Use finite numbers; the list is unchanged."} />;
}

export function BlueprintBoolListInput(props: ListInputProps<boolean>) {
  return <BlueprintLiteralListInput {...props} format={String} parse={parseBlueprintBoolList}
    invalidHint={props.zh ? "请输入 true/false 或 1/0；原列表未改动。" : "Use true/false or 1/0; the list is unchanged."} />;
}

function BlueprintLiteralListInput<T>({ value, label, zh, onCommit, format, parse, invalidHint }: ListInputProps<T> & {
  format: (value: T) => string;
  parse: (text: string) => T[] | null;
  invalidHint: string;
}) {
  const text = useMemo(() => value.map(format).join("\n"), [value, format]);
  const [draft, setDraft] = useState<string | null>(null);
  const [invalid, setInvalid] = useState(false);
  const discard = useRef(false);
  const hint = invalid
    ? invalidHint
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
            const next = parse(e.currentTarget.value);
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
