import { useState } from "react";

type Props = {
  label: string;
  zh: boolean;
  value: number;
  initial: number;
  min: number;
  max: number;
  step: number;
  change: (value: number) => void;
};

export function RenderNumber({ label, zh, value, initial, min, max, step, change }: Props) {
  const [draft, edit] = useState<string>();
  const reset = zh ? "复位" : "Reset";
  return (
    <div className="tr-number">
      <span>{label}</span>
      <input type="number" aria-label={label} min={min} max={max} step="any"
        value={draft ?? Number(value.toFixed(3))}
        onChange={e => edit(e.target.value)}
        onBlur={e => {
          const field = e.currentTarget;
          if (field.value && field.validity.valid && draft !== undefined) change(field.valueAsNumber);
          edit(undefined);
        }}
        onKeyDown={e => {
          if (e.key === "Escape") edit(undefined);
          if (e.key === "Enter") {
            e.preventDefault();
            if (e.currentTarget.reportValidity()) e.currentTarget.blur();
          }
        }}
      />
      <button aria-label={reset + " " + label} title={reset + " · " + initial} onClick={() => change(initial)}>↺</button>
      <input type="range" aria-label={label} min={min} max={max} step={step} value={value}
        onChange={e => change(e.target.valueAsNumber)} />
    </div>
  );
}
