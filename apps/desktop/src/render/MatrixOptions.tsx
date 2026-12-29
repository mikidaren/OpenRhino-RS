import { presets } from "./atmosphere";
import { styles } from "./matrix";
import type { Layout } from "./sheet";
import type { Tomo3DNamedView } from "../core/projectIO";

function choices<T>(items: T[], name: (item: T) => string, selected: T[], change: (values: T[]) => void) {
  return items.map((v, i) => (
    <label key={i} style={{ margin: "5px 0" }}>
      <input
        type="checkbox"
        checked={selected.includes(v)}
        onChange={(e) => change(e.target.checked ? [...selected, v] : selected.filter((x) => x !== v))}
      />
      {name(v)}
    </label>
  ));
}

type Axis<T> = [T[], (values: T[]) => void];
export function MatrixOptions({
  zh,
  views,
  skip,
  skies,
  modes,
  layout,
  setLayout,
  busy,
}: {
  zh: boolean;
  views: Tomo3DNamedView[];
  skip: Axis<string>;
  skies: Axis<number>;
  modes: Axis<number>;
  layout: Layout;
  setLayout: (v: Layout) => void;
  busy: boolean;
}) {
  const ids = views.map((v) => v.id);
  const active = ids.filter((id) => !skip[0].includes(id));
  return (
    <details>
      <summary>{zh ? "机位、天光与表现模式" : "Views, lighting & styles"}</summary>
      <fieldset disabled={busy} style={{ border: 0, padding: 0, minWidth: 0 }}>
        <b>{zh ? "机位" : "Views"}</b>
        {choices(
          ids,
          (id) => views.find((v) => v.id === id)!.name,
          active,
          (chosen) => skip[1](ids.filter((id) => !chosen.includes(id))),
        )}
        <b>{zh ? "天光 · 留空沿用机位" : "Lighting · default by view"}</b>
        {choices(
          presets.map((_, i) => i),
          (i) => presets[i].name[zh ? 0 : 1],
          ...skies,
        )}
        <b>{zh ? "表现 · 留空沿用当前" : "Style · default to current"}</b>
        {choices([0, 1, 2, 3], (i) => styles(zh)[i], ...modes)}
        <label>
          {zh ? "图板排版" : "Sheet layout"}
          <select value={layout} onChange={(e) => setLayout(e.target.value as Layout)}>
            <option value="2x2">2 × 2</option>
            <option value="3x2">3 × 2</option>
            <option value="strip">{zh ? "横排对比" : "Horizontal strip"}</option>
          </select>
        </label>
        <small>{zh ? "超出两行时自动续排" : "Extra rows added as needed"}</small>
      </fieldset>
    </details>
  );
}
