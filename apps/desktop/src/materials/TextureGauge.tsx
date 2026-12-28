import { useState } from "react";
import type { FinishTexture } from "./textures";
import { measure, type Mark, type Gauge } from "./calibration";
import "./calibration.css";

const units = { mm: 0.001, cm: 0.01, m: 1, in: 0.0254, ft: 0.3048 };
type Unit = keyof typeof units;
const format = (n: number) => Number(n.toPrecision(5));

export function Calibration({ tile, zh }: { tile: FinishTexture; zh: boolean }) {
  const tr = (cn: string, en: string) => (zh ? cn : en);
  const key = "tomo3d.gauge.v1." + tile.id;
  const [saved, save] = useState<Gauge | null>(() => JSON.parse(localStorage.getItem(key) ?? "null"));
  const [marks, setMarks] = useState<Mark[]>(saved ? [saved.start, saved.end] : []);
  const [unit, setUnit] = useState<Unit>("mm");
  const [length, setLength] = useState(saved ? String(saved.distance / units.mm) : "");
  const [aspect, setAspect] = useState(0);
  const [start, end] = marks;
  const distance = Number(length) * units[unit];
  const size = end && aspect ? measure({ start, end, distance }, aspect) : undefined;
  function store(gauge: Gauge | null) {
    if (gauge) localStorage.setItem(key, JSON.stringify(gauge));
    else localStorage.removeItem(key);
    save(gauge);
  }
  const label = tr("在图上依次点选已知长度的两端", "Pick both ends of a known length");
  return (
    <section className="fl-gauge">
      <b>{zh ? tile.zh : tile.name}</b>
      <div className="gauge-line">
        <span>{label}</span>
        <button
          type="button"
          onClick={() => {
            setMarks([
              [0, 0.5],
              [1, 0.5],
            ]);
            setLength(String(format((size?.width ?? tile.metres) / units[unit])));
          }}
        >
          {tr("整幅宽度", "Full width")}
        </button>
      </div>
      <div
        className="gauge-image"
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          const p: Mark = [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
          setMarks(start && !end ? [start, p] : [p]);
        }}
      >
        <img
          alt={label}
          draggable={false}
          src={tile.url}
          onLoad={(e) => setAspect(e.currentTarget.naturalWidth / e.currentTarget.naturalHeight)}
        />
        <svg aria-hidden="true">
          {end && (
            <line
              x1={start[0] * 100 + "%"}
              y1={start[1] * 100 + "%"}
              x2={end[0] * 100 + "%"}
              y2={end[1] * 100 + "%"}
            />
          )}
          {marks.map(([x, y], i) => (
            <circle key={i} cx={x * 100 + "%"} cy={y * 100 + "%"} r="4" />
          ))}
        </svg>
      </div>
      <div className="gauge-line">
        <input
          type="number"
          min="0"
          step="any"
          placeholder={tr("实际长度", "Known length")}
          aria-label={tr("实际长度", "Known length")}
          value={length}
          onChange={(e) => setLength(e.target.value)}
        />
        <select
          aria-label={tr("长度单位", "Length unit")}
          value={unit}
          onChange={(e) => {
            const u = e.target.value as Unit;
            if (length) setLength(String(Number((distance / units[u]).toPrecision(12))));
            setUnit(u);
          }}
        >
          {Object.keys(units).map((u) => (
            <option key={u}>{u}</option>
          ))}
        </select>
      </div>
      {size ? (
        <>
          <output>
            {tr("整张", "Full tile")} · {format(size.width / units[unit])} ×{" "}
            {format(size.height / units[unit])} {unit}
          </output>
          <div
            className="gauge-wall"
            style={{
              backgroundImage: 'url("' + tile.url + '")',
              backgroundSize: (size.width / 5) * 100 + "% " + (size.height / 3) * 100 + "%",
            }}
          />
          <span>
            {tr("5 × 3 米墙面预览", "5 × 3 m wall preview")} · {Number((5 / size.width).toFixed(2))}{" "}
            {tr("幅", "across")}
          </span>
        </>
      ) : (
        end && (
          <span role="status">
            {distance > 0
              ? tr("请选择两个不同位置", "Pick distinct points")
              : tr("请输入正长度", "Enter a positive length")}
          </span>
        )
      )}
      <div className="gauge-line">
        <button type="button" disabled={!size} onClick={() => store({ start, end, distance })}>
          {saved && saved.start === start && saved.end === end && saved.distance === distance
            ? tr("已保存", "Saved")
            : tr("保存本机校尺", "Save local reference")}
        </button>
        <button
          type="button"
          onClick={() => {
            store(null);
            setMarks([]);
            setLength("");
          }}
        >
          {tr("重置", "Reset")}
        </button>
      </div>
    </section>
  );
}
