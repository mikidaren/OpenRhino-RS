import { useEffect, useState } from "react";
import { Vector3 } from "three";
import { createSceneLight, type SceneLight } from "../viewport/lights";
import { fixturePhotometry, planckColor, type Photometry } from "./photometry";
import { RenderNumber } from "./RenderNumber";

const kinds = [
  ["PointLight", "点光", "Point light"],
  ["Spotlight", "聚光灯", "Spotlight"],
  ["RectangularLight", "矩形面光", "Rectangular area light"],
] as const;
type Kind = (typeof kinds)[number][0];
type Picking = { action: "add"; kind: Kind } | { action: "move" | "aim"; id: string };
export type Placement = { point: Vector3; normal: Vector3 };

type Props = {
  zh: boolean;
  lights: readonly SceneLight[];
  setLights: (lights: SceneLight[]) => void;
  documentId?: string;
  active: boolean;
};

export function useLightEditor({ zh, lights, setLights, documentId, active }: Props) {
  const [id, select] = useState("");
  const [kind, setKind] = useState<Kind>("Spotlight");
  const [pick, arm] = useState<Picking>();
  const eligible = lights.filter((entry) => kinds.some(([tag]) => tag === entry.kind));
  const light = eligible.find((entry) => entry.id === id);
  const tr = (cn: string, en: string) => zh ? cn : en;

  useEffect(() => { select(""); arm(undefined); }, [documentId]);
  useEffect(() => { if (!active) arm(undefined); }, [active]);
  useEffect(() => {
    if (!pick) return;
    const cancel = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        arm(undefined);
      }
    };
    window.addEventListener("keydown", cancel, true);
    return () => window.removeEventListener("keydown", cancel, true);
  }, [pick]);

  const update = (id: string, change: Partial<SceneLight>) =>
    setLights(lights.map((row) => row.id === id ? { ...row, ...change } : row));

  function place(hit?: Placement) {
    if (!pick || !hit) return;
    const { point, normal } = hit;
    if (!Number.isFinite(point.x) || !Number.isFinite(point.y) || !Number.isFinite(point.z)) return;
    if (!Number.isFinite(normal.x) || !Number.isFinite(normal.y) || !Number.isFinite(normal.z)) return;
    const normalLenSq = normal.lengthSq();
    if (!Number.isFinite(normalLenSq) || normalLenSq <= 1e-12) return;
    const unitNormal = normal.clone().divideScalar(Math.sqrt(normalLenSq));
    if (pick.action === "add") {
      const title = kinds.find(([tag]) => tag === pick.kind)!;
      const photometry = { kelvin: 3000, lumens: 900, size: [0.6, 0.3] as [number, number] };
      const position = point.clone().addScaledVector(unitNormal, pick.kind === "PointLight" ? 0.2 : 0.04);
      const next = createSceneLight(pick.kind, {
        id: crypto.randomUUID(),
        name: tr(title[1], title[2]) + " " + (lights.length + 1),
        position: position.toArray(),
        target: position.clone().addScaledVector(unitNormal, 1).toArray(),
        color: "#" + planckColor(photometry.kelvin).getHexString(),
        intensity: 1.5,
        distance: pick.kind === "RectangularLight" ? photometry.size[0] : 0,
        angleDeg: 28,
        castShadow: true,
        photometry,
      });
      setLights([...lights, next]);
      select(next.id);
    } else {
      const source = lights.find((row) => row.id === pick.id);
      if (source && pick.action === "aim") {
        const distSq = point.distanceToSquared(new Vector3(...source.position));
        if (!Number.isFinite(distSq) || distSq <= 1e-12) return;
        update(source.id, { target: point.toArray() });
      } else if (source) {
        const position = point.clone().addScaledVector(unitNormal, source.kind === "PointLight" ? 0.2 : 0.04);
        const delta = position.clone().sub(new Vector3(...source.position));
        const target = new Vector3(...source.target).add(delta);
        update(source.id, { position: position.toArray(), target: target.toArray() });
      }
    }
    arm(undefined);
  }

  function fields(source: SceneLight) {
    const values = fixturePhotometry(source);
    const set = (change: Partial<Photometry>) => {
      const photometry = { ...values, ...change };
      const lumens = Number.isFinite(photometry.lumens) ? Math.max(0, photometry.lumens) : 0;
      const kelvin = change.kelvin !== undefined && Number.isFinite(change.kelvin) ? change.kelvin : undefined;
      update(source.id, {
        photometry: { ...photometry, lumens },
        intensity: lumens / 600,
        ...(change.size === undefined ? {} : { distance: Number.isFinite(change.size[0]) ? Math.max(0.01, change.size[0]) : 0.01 }),
        ...(kelvin === undefined ? {} : { color: "#" + planckColor(kelvin).getHexString() }),
      });
    };
    return (
      <>
        <label><input type="checkbox" checked={source.enabled}
          onChange={(e) => update(source.id, { enabled: e.target.checked })} />
          {tr("开启", "On")}
        </label>
        <RenderNumber zh={zh} label={tr("光通量 lm", "Luminous flux lm")} initial={900}
          min={0} max={20000} step={50} value={values.lumens} change={(lumens) => set({ lumens })} />
        <RenderNumber zh={zh} label={tr("色温 K", "Color temperature K")} initial={3000}
          min={1800} max={10000} step={50} value={values.kelvin ?? 6500} change={(kelvin) => set({ kelvin })} />
        {source.kind === "Spotlight" && <RenderNumber zh={zh}
          label={tr("光束半角 °", "Beam half-angle °")} initial={28} min={1} max={89}
          step={1} value={source.angleDeg} change={(angleDeg) => update(source.id, { angleDeg })} />}
        {source.kind === "RectangularLight" && values.size.map((value, i) =>
          <RenderNumber key={i} zh={zh} label={i===0 ? tr("宽 m", "Width m") : tr("高 m", "Height m")}
            value={value} initial={i===0 ? 0.6 : 0.3} min={0.01} max={20} step={0.01}
            change={(n) => set({ size: i === 0 ? [n, values.size[1]] : [values.size[0], n] })} />)}
        <button type="button" onClick={() => arm({ action: "move", id: source.id })}>{tr("移动到面", "Move to surface")}</button>
        {source.kind !== "PointLight" && (
          <button type="button" onClick={() => arm({ action: "aim", id: source.id })}>{tr("拾取照射目标", "Aim at point")}</button>
        )}
        <button type="button" onClick={() => { setLights(lights.filter((row) => row.id !== source.id)); select(""); arm(undefined); }}>
          {tr("删除灯具", "Delete light")}
        </button>
      </>
    );
  }

  const panel = (
    <section className="tr-fixtures">
      <b>{tr("人工灯光", "Artificial lights")}</b>
      <div className="tr-fixture-actions">
        <select aria-label={tr("灯具类型", "Fixture type")} value={kind}
          onChange={(e) => setKind(e.target.value as Kind)}>
          {kinds.map(([tag, cn, en]) => <option key={tag} value={tag}>{tr(cn, en)}</option>)}
        </select>
        <button type="button" onClick={() => arm({ action: "add", kind })}>{tr("放置", "Place")}</button>
      </div>
      {eligible.length>0 && (
        <select aria-label={tr("选择灯具", "Select fixture")} value={light?.id ?? ""}
          onChange={(e) => select(e.target.value)}>
          <option value="">{tr("选择灯具", "Select fixture")}</option>
          {eligible.map((row) => <option key={row.id} value={row.id}>{row.name}</option>)}
        </select>
      )}
      {light && fields(light)}
    </section>
  );

  const overlay = pick && (
    <div className="tr-tile-hint">
      <span role="status">{pick.action === "aim" ? tr("点选照射目标", "Pick an aim point") : tr("点选安装面", "Pick a mounting surface")}</span>
      <button type="button" onClick={() => arm(undefined)}>{tr("取消", "Cancel")} · Esc</button>
    </div>
  );
  return { panel, overlay, place, picking: !!pick };
}
