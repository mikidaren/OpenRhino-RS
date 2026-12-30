import { controls, type Lighting, neutral, presets, type Atmosphere } from "./atmosphere";
import "./atmosphere.css";

export function AtmospherePanel({
  zh,
  value,
  edit,
  apply,
}: {
  zh: boolean;
  value: Atmosphere;
  edit: (next: Atmosphere) => void;
  apply: (next: Lighting) => void;
}) {
  return (
    <section className="tr-atmosphere">
      <div>
        {presets.map(({ name, ...p }) => (
          <button type="button" key={name[1]} onClick={() => apply(p)}>
            {name[zh ? 0 : 1]}
          </button>
        ))}
      </div>
      {controls.map(([key, cn, en, min, max, step]) => {
        const name = zh ? cn : en;
        return (
          <label key={key}>
            {name}
            <output>{value[key]}</output>
            <input
              aria-label={name}
              type="range"
              min={min}
              max={max}
              step={step}
              value={value[key]}
              onChange={(e) => {
                const next = e.target.valueAsNumber;
                if (Number.isFinite(next)) edit({ ...value, [key]: next });
              }}
            />
          </label>
        );
      })}
      <button type="button" onClick={() => edit(neutral)}>
        {zh ? "复位调色、直射光和雾" : "Reset grading, sun intensity & fog"}
      </button>
    </section>
  );
}
