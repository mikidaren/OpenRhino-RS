import { lazy, Suspense, useMemo, useState } from "react";
import type { ExperimentResult, ExportFormat, PluginRegistry, Tomo3DPlugin } from "../sdk";
import type { RunStudy } from "../study";
import { researchExporters } from "../exporters";
import { downloadProject } from "../../app/projectPersistence";
import { runnable } from "./catalog";


interface Props {
  plugin: Tomo3DPlugin;
  registry: PluginRegistry;
  initial: string;
  study?: RunStudy;
  run(command: string): void;
  close(): void;
}

const units: Record<string, string> = {
  Volume: "m³", SurfaceArea: "m²", Latitude: "°", WindSpeed: "m/s", WindDir: "°", Width: "m", Depth: "m", Height: "m",
};

function StudyForm({ plugin, registry, initial: name, study, run }: Props) {
  const [result, setResult] = useState<ExperimentResult>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const route = registry.resolveCommand(name);
  if (!route || route.manifest.id !== plugin.manifest.id) return null;
  const fields = route.fields ?? route.schema;
  const preview = result?.rows.slice(0, 100) ?? [];
  const columns = [...new Set(preview.flatMap(row => Object.keys(row)))];
  const formats: ExportFormat[] = ["csv", "json", "zip"];
  if (result?.geojson) formats.push("geojson");
  if (result?.jsonld) formats.push("jsonld");
  const save = async (format: ExportFormat) => {
    if (!result) return;
    try {
      const exporter = registry.exporter(plugin.manifest.id, format) ?? researchExporters[format];
      downloadProject(await exporter(result), name + "." + format);
    } catch (err) { setError(String(err)); }
  };
  return <>
    {name === "RadiantComfort" ? <small>六向站姿 MRT / UTCI · UTCI 使用 10 m 高度风速，按未舍入数值分级。水汽压上限 5 kPa，MRT 减气温超出 −30 至 70 °C 的点在 UTCI 图上留空。 标高单位 m，辐射单位 W/m²，温度单位 °C。使用 NOAA、各向同性天空和一次漫反射。站点留空沿用场景，无场景时用北京 2026-12-21 正午。未标定网格和资产使用情景参数，向下逃逸按黑体边界。标定 JSON 示例 <code>{'{"objects":{"对象ID":{"source":"实测记录","albedo":0.2,"emissivity":0.95,"temperatureC":30}}}'}</code>，也可用 materials 按材质 ID 指定。</small> : name === "SolarHours" ? <small>NOAA · 空白站点参数沿用场景，无物理太阳时默认 39.9°N、116.4°E、UTC+8、北向 0°、2026-12-21。按当地标准时、水平网格中心和绝对标高采样。DNI 与 DHI 为日间恒定情景值（W/m²），可用逐时数据覆盖。散射采用各向同性天空，未含反射。达标率按输入阈值统计，不作规范认定。</small> : name === "ViewFactors" ? <small>Rust BVH · 水平网格中心采样，Height 为绝对标高（米）。包含可见资产实例和透明裁切，植被与地面按图层名匹配，其余三角网格计为建筑，忽略热力图。逃逸算天空，请显式建地面。SVF 按半球投影面积加权，GVI 取全球面占比。</small> : plugin.manifest.id === "urban-microclimate" && <small>当前为简化模型，遮挡按包围盒估算。</small>}
    <form onSubmit={async e => {
      e.preventDefault();
      if (!study) return run(name);
      const data = new FormData(e.currentTarget);
      const options: Record<string, string> = {};
      for (const key of Object.keys(fields)) {
        const value = data.get(key);
        if (typeof value === "string" && value !== "") options[key] = value;
      }
      setError(""); setResult(undefined); setBusy(true);
      try {
        if (!await study(name, "", options, setResult)) setError("未找到命令 · " + name);
      } catch (err) { setError(String(err)); }
      finally { setBusy(false); }
    }} onChange={() => { setResult(undefined); setError(""); }}>
      <fieldset disabled={busy} className="study-fields">
        {Object.entries(fields).map(([key, spec]) => {
          const choices = spec.type === "boolean" ? ["true", "false"] : spec.type === "string" ? spec.choices : undefined;
          return <label key={key}>{spec.label ?? key} {units[key] && <small>({units[key]})</small>}
            {choices ? <select name={key} required={spec.required} defaultValue={String(spec.default ?? "")}>
              {spec.default === undefined && <option value="">—</option>}
              {choices.map(choice => <option key={choice}>{choice}</option>)}
            </select> : <input name={key} type={spec.type === "number" ? "number" : "text"}
              step="any" required={spec.required} defaultValue={spec.default === undefined ? "" : String(spec.default)}
              min={spec.type === "number" ? spec.min : undefined} max={spec.type === "number" ? spec.max : undefined} />}
          </label>;
        })}
      </fieldset>
      <div className="study-actions">
        <button type="submit" className="study-primary" disabled={busy}>{busy ? "计算中…" : "运行 " + name}</button>
        <button type="reset" disabled={busy} onClick={() => { setResult(undefined); setError(""); }}>重置</button>
      </div>
    </form>
    {error && <p role="alert">{error}</p>}
    {result && <section aria-label="实验结果">
      <div className="study-actions"><strong>结果 · {result.rows.length} 行</strong>
        {formats.map(format => <button type="button" key={format} onClick={() => void save(format)}>{format.toUpperCase()} ↓</button>)}
      </div>
      <div className="study-scroll"><table><thead><tr>{columns.map(k => <th key={k}>{k}</th>)}</tr></thead>
        <tbody>{preview.map((row, i) => <tr key={i}>{columns.map(k =>
          <td key={k}>{typeof row[k] === "number" ? Number(row[k].toPrecision(7)) : String(row[k] ?? "—")}</td>)}</tr>)}</tbody></table></div>
      {result.rows.length > 100 && <small>预览前 100 行，导出包含全部数据。</small>}
      <details><summary>实验记录 · {result.manifest.algorithmVersion} · {result.manifest.commit?.slice(0, 8) ?? "无版本信息"}</summary>
        <pre>{JSON.stringify(result.manifest.parameters, null, 2)}</pre></details>
    </section>}
  </>;
}

export default function Workbench(props: Props) {
  const { plugin, registry, close, run } = props;
  const [name, setName] = useState(props.initial);
  const [panelId, setPanelId] = useState(() => props.initial ? "" : Object.keys(registry.panels(plugin.manifest.id))[0] ?? "");
  const [check, setCheck] = useState("");
  const panels = registry.panels(plugin.manifest.id);
  const panel = panelId ? panels[panelId] : undefined;
  const Custom = useMemo(() => panel && lazy(panel.load), [panel]);
  return <section className="tomo-study" aria-label="科研工作台">
    <div className="study-actions"><button onClick={close}>← 插件中心</button><strong>{plugin.manifest.name}</strong></div>
    <div className="study-actions">
      {runnable(registry, plugin).map(command => <button key={command} aria-pressed={!panel && command === name}
        onClick={() => { setName(command); setPanelId(""); }}>{command}</button>)}
      {Object.entries(panels).map(([id, item]) => <button key={id} aria-pressed={panelId === id}
        onClick={() => setPanelId(id)}>{item.title}</button>)}
    </div>
    <div className="study-actions">
      {plugin.selfCheck ? <button onClick={async () => {
        try { setCheck("通过 · " + await plugin.selfCheck!()); }
        catch (err) { setCheck("失败 · " + String(err)); }
      }}>物理自检</button> : <small>未提供物理自检</small>}
      <span role="status">{check}</span>
    </div>
    {Custom ? <Suspense fallback="加载面板…"><Custom manifest={plugin.manifest} run={run} close={close} /></Suspense>
      : <StudyForm key={name} {...props} initial={name} />}
  </section>;
}
