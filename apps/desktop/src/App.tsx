import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  AlertTriangle,
  Box,
  CheckCircle2,
  Download,
  Eye,
  EyeOff,
  Layers,
  Rocket,
  Timer,
} from "lucide-react";
import Viewport3D from "./components/Viewport3D";
import BlueprintCanvas from "./components/BlueprintCanvas";
import CommandBar from "./components/CommandBar";
import FreeCADModal from "./components/FreeCADModal";
import {
  evaluateBlueprint,
  exportIges,
  exportObj,
  exportStep,
  getCatalog,
  getPresets,
  isTauriRuntime,
} from "./api/bridge";
import type {
  BlueprintGraph,
  CameraPreset,
  DisplayMode,
  EvaluationResult,
  NodeInstance,
  NodeSpec,
  PinValue,
  TriMeshData,
} from "./types/blueprint";

type LayoutMode = "split" | "viewport" | "blueprint";

const NODE_X_GAP = 70;

const EMPTY_GRAPH: BlueprintGraph = {
  version: "1.0",
  name: "Untitled Blueprint",
  description: "",
  nodes: [],
  wires: [],
};

function cloneGraph(g: BlueprintGraph): BlueprintGraph {
  return JSON.parse(JSON.stringify(g)) as BlueprintGraph;
}

function uid(prefix: string): string {
  const rand =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID().slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  return `${prefix}_${rand}`;
}

function specFor(catalog: NodeSpec[], kind: string): NodeSpec | undefined {
  return catalog.find((s) => s.kind === kind);
}

function defaultParams(spec: NodeSpec | undefined): Record<string, PinValue> {
  const params: Record<string, PinValue> = {};
  spec?.inputs.forEach((p) => {
    if (p.default_value) params[p.id] = JSON.parse(JSON.stringify(p.default_value)) as PinValue;
  });
  return params;
}

function meshBounds(mesh: TriMeshData) {
  let minX = Infinity, minY = Infinity, minZ = Infinity;
  let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
  mesh.positions.forEach((p) => {
    minX = Math.min(minX, p[0]); minY = Math.min(minY, p[1]); minZ = Math.min(minZ, p[2]);
    maxX = Math.max(maxX, p[0]); maxY = Math.max(maxY, p[1]); maxZ = Math.max(maxZ, p[2]);
  });
  const fmt = (v: number) => (Number.isFinite(v) ? v.toFixed(1) : "—");
  return {
    min: `${fmt(minX)}, ${fmt(minY)}, ${fmt(minZ)}`,
    max: `${fmt(maxX)}, ${fmt(maxY)}, ${fmt(maxZ)}`,
  };
}

export default function App() {
  const [catalog, setCatalog] = useState<NodeSpec[]>([]);
  const [presets, setPresets] = useState<BlueprintGraph[]>([]);
  const [graph, setGraph] = useState<BlueprintGraph>(EMPTY_GRAPH);
  const [result, setResult] = useState<EvaluationResult | null>(null);
  const [compiling, setCompiling] = useState(false);
  const [autoEval, setAutoEval] = useState(true);
  const [displayMode, setDisplayMode] = useState<DisplayMode>("shaded");
  const [cameraPreset, setCameraPreset] = useState<CameraPreset>("perspective");
  const [fitSignal, setFitSignal] = useState(0);
  const [layoutMode, setLayoutMode] = useState<LayoutMode>("split");
  const [showSidebar, setShowSidebar] = useState(true);
  const [freeCadOpen, setFreeCadOpen] = useState(false);
  const [status, setStatus] = useState("Ready — Ctrl+B compiles the blueprint.");
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [selectedMeshId, setSelectedMeshId] = useState<string | null>(null);
  const [hiddenMeshIds, setHiddenMeshIds] = useState<string[]>([]);

  const graphRef = useRef(graph);
  graphRef.current = graph;
  const catalogRef = useRef(catalog);
  catalogRef.current = catalog;
  const resultRef = useRef(result);
  resultRef.current = result;

  const isTauri = useMemo(() => isTauriRuntime(), []);

  /* ---------------- compile / evaluate ---------------- */
  const compileGraph = useCallback(async (g: BlueprintGraph): Promise<EvaluationResult | null> => {
    setCompiling(true);
    try {
      const res = await evaluateBlueprint(cloneGraph(g));
      resultRef.current = res;
      setResult(res);
      const errors = res.diagnostics.filter((d) =>
        d.severity.toLowerCase().includes("error"),
      ).length;
      setStatus(
        `Build “${g.name}”: ${res.meshes.length} meshes · ${res.curves.length} curves · ` +
          `${res.total_duration_ms.toFixed(1)} ms${errors ? ` · ${errors} error(s)` : " · no errors"}`,
      );
      return res;
    } catch (e) {
      setStatus(`Build failed: ${e instanceof Error ? e.message : String(e)}`);
      return null;
    } finally {
      setCompiling(false);
    }
  }, []);

  /* ---------------- initial load ---------------- */
  useEffect(() => {
    let cancelled = false;
    (async () => {
      setStatus("Loading node catalog & presets from Rust core…");
      try {
        const [cat, pres] = await Promise.all([getCatalog(), getPresets()]);
        if (cancelled) return;
        catalogRef.current = cat;
        setCatalog(cat);
        setPresets(pres);
        if (pres.length > 0) {
          graphRef.current = cloneGraph(pres[0]);
          setGraph(cloneGraph(pres[0]));
          setStatus(`Loaded preset “${pres[0].name}” (${cat.length} node types) — compiling…`);
        } else {
          setStatus(`Catalog loaded (${cat.length} node types). Right-click the blueprint to add nodes.`);
        }
      } catch (e) {
        if (!cancelled) {
          setStatus(`Backend load failed: ${e instanceof Error ? e.message : String(e)}`);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  /* ---------------- auto-eval (debounced) ---------------- */
  useEffect(() => {
    if (!autoEval) return;
    const t = window.setTimeout(() => {
      void compileGraph(graphRef.current);
    }, 220);
    return () => window.clearTimeout(t);
  }, [graph, autoEval, compileGraph]);

  /* ---------------- Ctrl+B compile ---------------- */
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        void compileGraph(graphRef.current);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [compileGraph]);

  /* ---------------- graph mutation helpers ---------------- */
  const handlePresetSelect = useCallback((preset: BlueprintGraph) => {
    const next = cloneGraph(preset);
    graphRef.current = next;
    setGraph(next);
    setSelectedNodeId(null);
    setStatus(`Preset loaded: “${next.name}”`);
  }, []);

  const insertPreset = useCallback((preset: BlueprintGraph) => {
    const g = graphRef.current;
    const idMap = new Map<string, string>();
    preset.nodes.forEach((n) => idMap.set(n.id, uid("node")));
    const maxY = g.nodes.reduce((m, n) => Math.max(m, n.position[1]), 0);
    const offsetY = g.nodes.length ? maxY + 70 : 0;
    const newNodes: NodeInstance[] = preset.nodes.map((n) => ({
      ...n,
      id: idMap.get(n.id) ?? uid("node"),
      position: [n.position[0], n.position[1] + offsetY] as [number, number],
      params: JSON.parse(JSON.stringify(n.params ?? {})) as Record<string, PinValue>,
    }));
    const newWires = preset.wires
      .filter((w) => idMap.has(w.from_node) && idMap.has(w.to_node))
      .map((w) => ({
        ...w,
        id: uid("wire"),
        from_node: idMap.get(w.from_node) as string,
        to_node: idMap.get(w.to_node) as string,
      }));
    const next: BlueprintGraph = {
      ...g,
      nodes: [...g.nodes, ...newNodes],
      wires: [...g.wires, ...newWires],
    };
    graphRef.current = next;
    setGraph(next);
    setStatus(`Inserted preset “${preset.name}” (${newNodes.length} nodes) into the blueprint.`);
  }, []);

  const insertPrimitive = useCallback(
    (solidKind: string, outputName: string, rgb: [number, number, number]) => {
      const cat = catalogRef.current;
      const solidSpec = specFor(cat, solidKind);
      const eventSpec = specFor(cat, "event.on_build");
      const outputSpec = specFor(cat, "output.viewport");
      if (!solidSpec || !outputSpec) {
        setStatus(
          `Cannot add ${solidKind}: catalog entry missing (catalog has ${cat.length} nodes — still loading?).`,
        );
        return;
      }
      const g = graphRef.current;
      const maxX = g.nodes.reduce((m, n) => Math.max(m, n.position[0]), 0);
      const x = g.nodes.length ? maxX + NODE_X_GAP : 48;
      const y = 56 + (g.nodes.length % 4) * 36;
      const eventNode: NodeInstance | null = eventSpec
        ? { id: uid("node"), kind: "event.on_build", position: [x, y], params: defaultParams(eventSpec), label: null }
        : null;
      const solidNode: NodeInstance = {
        id: uid("node"),
        kind: solidKind,
        position: [x + (eventNode ? 300 : 0), y],
        params: defaultParams(solidSpec),
        label: null,
      };
      const outParams = defaultParams(outputSpec);
      const setStr = (id: string, v: string) => {
        if (outputSpec.inputs.some((p) => p.id === id)) outParams[id] = { kind: "String", value: v };
      };
      const setInt = (id: string, v: number) => {
        if (outputSpec.inputs.some((p) => p.id === id)) outParams[id] = { kind: "Int", value: v };
      };
      setStr("name", outputName);
      setStr("layer", "RhinoCommands");
      setInt("r", rgb[0]);
      setInt("g", rgb[1]);
      setInt("b", rgb[2]);
      const outputNode: NodeInstance = {
        id: uid("node"),
        kind: "output.viewport",
        position: [solidNode.position[0] + 310, y],
        params: outParams,
        label: null,
      };
      const execOutPin = eventSpec?.outputs[0]?.id ?? "exec";
      const execInPin = outputSpec.inputs.find((p) => p.pin_type === "Exec")?.id ?? "exec";
      const geoOutPin = solidSpec.outputs.find((p) => p.pin_type === "Geometry")?.id ?? "geometry";
      const geoInPin = outputSpec.inputs.find((p) => p.pin_type === "Geometry")?.id ?? "geometry";
      const wires = [
        ...(eventNode
          ? [{ id: uid("wire"), from_node: eventNode.id, from_pin: execOutPin, to_node: outputNode.id, to_pin: execInPin }]
          : []),
        { id: uid("wire"), from_node: solidNode.id, from_pin: geoOutPin, to_node: outputNode.id, to_pin: geoInPin },
      ];
      const next: BlueprintGraph = {
        ...g,
        nodes: [...g.nodes, ...(eventNode ? [eventNode] : []), solidNode, outputNode],
        wires: [...g.wires, ...wires],
      };
      graphRef.current = next;
      setGraph(next);
      setStatus(`Added ${outputName} (${solidKind}) — drag its pins on the canvas to rewire.`);
    },
    [],
  );

  /* ---------------- exports ---------------- */
  const doExport = useCallback(
    async (kind: "step" | "iges" | "obj") => {
      let res = resultRef.current;
      if (!res) res = await compileGraph(graphRef.current);
      if (!res || (res.meshes.length === 0 && res.curves.length === 0)) {
        setStatus("Export failed: no geometry yet — compile the blueprint first (Ctrl+B).");
        return;
      }
      try {
        const path =
          kind === "step"
            ? await exportStep(res.meshes, res.curves, "openrhino_export.step")
            : kind === "iges"
              ? await exportIges(res.meshes, res.curves, "openrhino_export.iges")
              : await exportObj(res.meshes, "openrhino_export.obj");
        setStatus(`Exported ${kind.toUpperCase()} → ${path}`);
      } catch (e) {
        setStatus(`Export ${kind.toUpperCase()} failed: ${e instanceof Error ? e.message : String(e)}`);
      }
    },
    [compileGraph],
  );

  /* ---------------- Rhino commands ---------------- */
  const handleCommand = useCallback(
    async (raw: string) => {
      const key = raw.trim().toLowerCase().replace(/[\s_-]/g, "");
      const findPreset = (needle: string) =>
        presets.find((p) => p.name.toLowerCase().includes(needle));

      switch (key) {
        case "box":
          insertPrimitive("solid.box", "Box", [198, 110, 58]);
          return;
        case "cylinder":
          insertPrimitive("solid.cylinder", "Cylinder", [72, 148, 196]);
          return;
        case "sphere":
          insertPrimitive("solid.sphere", "Sphere", [132, 178, 92]);
          return;
        case "tower": {
          const p = findPreset("tower");
          if (p) insertPreset(p);
          else insertPrimitive("solid.loft_tower", "TowerFacade", [112, 148, 184]);
          return;
        }
        case "pavilion": {
          const p = findPreset("pavilion");
          if (p) insertPreset(p);
          else insertPrimitive("solid.box", "PavilionDeck", [196, 154, 92]);
          return;
        }
        case "flange": {
          const p = findPreset("flange");
          if (p) insertPreset(p);
          else insertPrimitive("solid.cylinder", "FlangeBody", [176, 176, 182]);
          return;
        }
        case "build":
        case "compile":
        case "evaluate":
        case "run":
          await compileGraph(graphRef.current);
          return;
        case "exportstep":
          await doExport("step");
          return;
        case "exportiges":
          await doExport("iges");
          return;
        case "exportobj":
          await doExport("obj");
          return;
        case "syncfreecad":
        case "freecad":
        case "freecadsync":
          setFreeCadOpen(true);
          setStatus("FreeCAD Live Bridge opened — sync writes STEP and drives FreeCADCmd.");
          return;
        case "shaded":
          setDisplayMode("shaded");
          setStatus("Display mode: Shaded");
          return;
        case "wireframe":
          setDisplayMode("wireframe");
          setStatus("Display mode: Wireframe");
          return;
        case "ghosted":
          setDisplayMode("ghosted");
          setStatus("Display mode: Ghosted");
          return;
        case "xray":
          setDisplayMode("xray");
          setStatus("Display mode: X-Ray");
          return;
        case "zoomextents":
        case "zoom":
        case "extents":
          setFitSignal((s) => s + 1);
          setStatus("Zoom Extents");
          return;
        case "top":
          setCameraPreset("top");
          setStatus("View: Top");
          return;
        case "front":
          setCameraPreset("front");
          setStatus("View: Front");
          return;
        case "right":
          setCameraPreset("right");
          setStatus("View: Right");
          return;
        case "perspective":
          setCameraPreset("perspective");
          setStatus("View: Perspective");
          return;
        case "help":
        case "?":
          setStatus(
            "Commands: Box · Cylinder · Sphere · Tower · Pavilion · Flange · Build · ExportSTEP · ExportIGES · ExportOBJ · SyncFreeCAD · Shaded · Wireframe · Ghosted · XRay · ZoomExtents · Help",
          );
          return;
        default: {
          const p = presets.find(
            (x) => x.name.toLowerCase().replace(/[\s_-]/g, "") === key,
          );
          if (p) {
            handlePresetSelect(p);
            return;
          }
          setStatus(`Unknown command “${raw}”. Type Help to list Rhino commands.`);
        }
      }
    },
    [compileGraph, doExport, insertPreset, insertPrimitive, presets, handlePresetSelect],
  );

  /* ---------------- imported CAD ---------------- */
  const handleImportMeshes = useCallback((imported: TriMeshData[]) => {
    if (imported.length === 0) return;
    setResult((prev) => {
      const existing = new Set((prev?.meshes ?? []).map((m) => m.id));
      const fresh = imported.map((m, i) =>
        existing.has(m.id) ? { ...m, id: `${m.id}_import_${i}` } : m,
      );
      const base: EvaluationResult = prev ?? {
        meshes: [],
        curves: [],
        diagnostics: [],
        timings: [],
        total_duration_ms: 0,
        freecad_sync_requested: false,
        step_export_path: null,
      };
      const next = { ...base, meshes: [...base.meshes, ...fresh] };
      resultRef.current = next;
      return next;
    });
    setStatus(`Imported ${imported.length} CAD mesh(es) into the scene.`);
  }, []);

  /* ---------------- scene sidebar data ---------------- */
  const layers = useMemo(() => {
    const map = new Map<string, TriMeshData[]>();
    (result?.meshes ?? []).forEach((m) => {
      const layer = m.layer || "Default";
      const arr = map.get(layer) ?? [];
      arr.push(m);
      map.set(layer, arr);
    });
    return Array.from(map.entries()).map(([name, meshes]) => ({ name, meshes }));
  }, [result]);

  const curveKinds = useMemo(() => {
    const map = new Map<string, number>();
    (result?.curves ?? []).forEach((c) => map.set(c.kind, (map.get(c.kind) ?? 0) + 1));
    return Array.from(map.entries());
  }, [result]);

  const hiddenSet = useMemo(() => new Set(hiddenMeshIds), [hiddenMeshIds]);
  const toggleMesh = (id: string) =>
    setHiddenMeshIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  const toggleLayer = (ids: string[]) => {
    const allHidden = ids.every((id) => hiddenSet.has(id));
    setHiddenMeshIds((prev) => {
      if (allHidden) return prev.filter((x) => !ids.includes(x));
      return Array.from(new Set([...prev, ...ids]));
    });
  };

  const selectedMesh = (result?.meshes ?? []).find((m) => m.id === selectedMeshId) ?? null;
  const presetValue = presets.some((p) => p.name === graph.name) ? graph.name : "";
  const sortedTimings = useMemo(
    () => [...(result?.timings ?? [])].sort((a, b) => b.duration_us - a.duration_us).slice(0, 7),
    [result],
  );
  const nodeKindById = useMemo(() => {
    const m = new Map<string, string>();
    graph.nodes.forEach((n) => m.set(n.id, n.kind));
    return m;
  }, [graph]);

  return (
    <div className="app">
      {/* ======================= Top bar ======================= */}
      <header className="topbar">
        <div className="topbar__brand">
          <span className="logo-mark">
            <Box size={18} />
          </span>
          <div className="topbar__titles">
            <h1>OpenRhino-RS</h1>
            <p>Parametric CAD · UE Blueprint · FreeCAD Live Bridge</p>
          </div>
        </div>

        <span className={`runtime-badge${isTauri ? " is-tauri" : " is-browser"}`} title={isTauri ? "Commands run in the Rust core via Tauri v2" : "Browser preview: lightweight JS evaluator bridge"}>
          <span className="runtime-badge__dot" />
          {isTauri ? "Rust / Tauri Runtime" : "Browser Preview"}
        </span>

        <label className="topbar__preset">
          Preset
          <select
            value={presetValue}
            onChange={(e) => {
              const p = presets.find((x) => x.name === e.target.value);
              if (p) handlePresetSelect(p);
            }}
            aria-label="Preset selector"
          >
            <option value="" disabled>
              {presets.length ? "Select preset…" : "Loading presets…"}
            </option>
            {presets.map((p) => (
              <option key={p.name} value={p.name}>
                {p.name}
              </option>
            ))}
          </select>
        </label>

        <span className="topbar__spacer" />

        <button type="button" className="topbar-btn" onClick={() => void doExport("step")} title="Export current geometry as STEP AP214">
          <Download size={14} /> Quick Export STEP
        </button>
        <button type="button" className="topbar-btn topbar-btn--freecad" onClick={() => setFreeCadOpen(true)} title="Open the FreeCAD Live Bridge">
          <Rocket size={14} /> FreeCAD Sync
        </button>

        <div className="layout-seg" role="group" aria-label="Layout mode">
          {(
            [
              { id: "split", label: "Split" },
              { id: "viewport", label: "3D Viewport" },
              { id: "blueprint", label: "Blueprint" },
            ] as { id: LayoutMode; label: string }[]
          ).map((m) => (
            <button
              key={m.id}
              type="button"
              className={layoutMode === m.id ? "is-active" : ""}
              onClick={() => setLayoutMode(m.id)}
            >
              {m.label}
            </button>
          ))}
        </div>
      </header>

      {/* ======================= Rhino command bar ======================= */}
      <CommandBar status={status} onCommand={handleCommand} />

      {/* ======================= Workspace ======================= */}
      <main className={`workspace workspace--${layoutMode}`}>
        {layoutMode !== "blueprint" && (
          <section className="pane pane--viewport">
            <div className="pane-header">
              <Box size={14} />
              <span>3D Viewport — {graph.name}</span>
              <span className="pane-header__dim">Z-up · XY construction plane · click object to select</span>
              <span className="pane-header__spacer" />
              <button
                type="button"
                className={`pane-toggle${showSidebar ? " is-on" : ""}`}
                onClick={() => setShowSidebar((v) => !v)}
                title="Toggle Scene Objects / Layers sidebar"
              >
                <Layers size={13} /> Scene
              </button>
            </div>
            <div className="viewport-row">
              <Viewport3D
                result={result}
                displayMode={displayMode}
                cameraPreset={cameraPreset}
                hiddenMeshIds={hiddenMeshIds}
                selectedMeshId={selectedMeshId}
                fitSignal={fitSignal}
                onDisplayModeChange={setDisplayMode}
                onCameraPresetChange={setCameraPreset}
                onSelectMesh={setSelectedMeshId}
              />
              {showSidebar && (
                <aside className="scene-sidebar">
                  <div className="scene-sidebar__section">
                    <h3>
                      <Layers size={12} /> Layers
                    </h3>
                    {layers.length === 0 && <p className="scene-sidebar__empty">No layers — compile to generate geometry.</p>}
                    {layers.map((layer) => {
                      const allHidden = layer.meshes.every((m) => hiddenSet.has(m.id));
                      const tris = layer.meshes.reduce((s, m) => s + Math.floor(m.indices.length / 3), 0);
                      return (
                        <div key={layer.name} className="layer-row">
                          <span className="layer-row__name" title={layer.name}>{layer.name}</span>
                          <span className="layer-row__count">{layer.meshes.length} obj · {tris.toLocaleString()} tri</span>
                          <button
                            type="button"
                            className="eye-btn"
                            onClick={() => toggleLayer(layer.meshes.map((m) => m.id))}
                            title={allHidden ? "Show layer" : "Hide layer"}
                            aria-label={`${allHidden ? "Show" : "Hide"} layer ${layer.name}`}
                          >
                            {allHidden ? <EyeOff size={13} /> : <Eye size={13} />}
                          </button>
                        </div>
                      );
                    })}
                  </div>

                  <div className="scene-sidebar__section">
                    <h3>Scene Objects</h3>
                    {(result?.meshes ?? []).length === 0 && (
                      <p className="scene-sidebar__empty">No objects yet.</p>
                    )}
                    {(result?.meshes ?? []).map((mesh) => {
                      const hidden = hiddenSet.has(mesh.id);
                      const col = mesh.color;
                      const maxC = Math.max(col[0], col[1], col[2], 1);
                      const div = maxC > 1.001 ? 255 : 1;
                      const rgb = `rgb(${Math.round(col[0] / div * 255)}, ${Math.round(col[1] / div * 255)}, ${Math.round(col[2] / div * 255)})`;
                      return (
                        <div
                          key={mesh.id}
                          className={`object-row${mesh.id === selectedMeshId ? " is-selected" : ""}${hidden ? " is-hidden" : ""}`}
                          onClick={() => setSelectedMeshId(mesh.id)}
                          title={`${mesh.name} · ${mesh.layer}`}
                        >
                          <span className="object-row__swatch" style={{ background: rgb }} />
                          <span className="object-row__main">
                            <span className="object-row__name">{mesh.name || mesh.id}</span>
                            <span className="object-row__sub">
                              {mesh.layer} · {Math.floor(mesh.indices.length / 3).toLocaleString()} tri
                            </span>
                          </span>
                          <button
                            type="button"
                            className="eye-btn"
                            onClick={(e) => {
                              e.stopPropagation();
                              toggleMesh(mesh.id);
                            }}
                            title={hidden ? "Show object" : "Hide object"}
                            aria-label={`${hidden ? "Show" : "Hide"} ${mesh.name}`}
                          >
                            {hidden ? <EyeOff size={13} /> : <Eye size={13} />}
                          </button>
                        </div>
                      );
                    })}
                    {curveKinds.length > 0 && (
                      <>
                        <h4 className="scene-sidebar__subhead">Curves</h4>
                        {curveKinds.map(([kind, count]) => (
                          <div key={kind} className="curve-row">
                            <span className="curve-row__dot" />
                            {kind} <span className="layer-row__count">× {count}</span>
                          </div>
                        ))}
                      </>
                    )}
                  </div>

                  {selectedMesh && (
                    <div className="scene-sidebar__section scene-sidebar__details">
                      <h3>Selected Object</h3>
                      <dl>
                        <dt>Name</dt><dd>{selectedMesh.name || selectedMesh.id}</dd>
                        <dt>Layer</dt><dd>{selectedMesh.layer}</dd>
                        <dt>Triangles</dt><dd>{Math.floor(selectedMesh.indices.length / 3).toLocaleString()}</dd>
                        <dt>Vertices</dt><dd>{selectedMesh.positions.length.toLocaleString()}</dd>
                        <dt>BBox min</dt><dd>{meshBounds(selectedMesh).min}</dd>
                        <dt>BBox max</dt><dd>{meshBounds(selectedMesh).max}</dd>
                      </dl>
                    </div>
                  )}
                </aside>
              )}
            </div>
          </section>
        )}

        {layoutMode !== "viewport" && (
          <section className="pane pane--blueprint">
            <BlueprintCanvas
              graph={graph}
              catalog={catalog}
              presets={presets}
              result={result}
              selectedNodeId={selectedNodeId}
              onSelectedNodeChange={setSelectedNodeId}
              onGraphChange={(g) => {
                graphRef.current = g;
                setGraph(g);
              }}
              onCompile={() => {
                void compileGraph(graphRef.current);
              }}
              compiling={compiling}
              autoEval={autoEval}
              onAutoEvalChange={setAutoEval}
              onPresetSelect={handlePresetSelect}
            />

            {/* ---------- Diagnostics / timings ---------- */}
            <div className="diagnostics-bar">
              <div className="diagnostics-bar__head">
                <span>
                  <Activity size={13} /> Diagnostics / Timings
                </span>
                {result ? (
                  <>
                    <span className="diag-chip">
                      <Timer size={11} /> {result.total_duration_ms.toFixed(2)} ms total
                    </span>
                    {result.freecad_sync_requested && (
                      <span className="diag-chip diag-chip--freecad">freecad.sync requested</span>
                    )}
                    {result.step_export_path && (
                      <span className="diag-chip diag-chip--path" title={result.step_export_path}>
                        STEP: {result.step_export_path}
                      </span>
                    )}
                  </>
                ) : (
                  <span className="diag-chip">not compiled yet — Ctrl+B</span>
                )}
              </div>
              <div className="diagnostics-bar__body">
                <div className="diagnostics-list">
                  {!result && <p className="diag-empty">Press Compile (or Ctrl+B) to evaluate the blueprint.</p>}
                  {result && result.diagnostics.length === 0 && (
                    <p className="diag-empty diag-empty--ok">
                      <CheckCircle2 size={13} /> No diagnostics — graph evaluated cleanly.
                    </p>
                  )}
                  {(result?.diagnostics ?? []).map((d, i) => {
                    const sev = d.severity.toLowerCase();
                    const isError = sev.includes("error") || sev.includes("fatal");
                    return (
                      <div key={i} className={`diag-row${isError ? " is-error" : sev.includes("warn") ? " is-warn" : ""}`}>
                        {isError ? <AlertTriangle size={12} /> : <CheckCircle2 size={12} />}
                        <span className="diag-row__sev">{d.severity}</span>
                        {d.node_id && (
                          <span className="diag-row__node" title={d.node_id}>
                            {nodeKindById.get(d.node_id) ?? d.node_id}
                          </span>
                        )}
                        <span className="diag-row__msg">{d.message}</span>
                      </div>
                    );
                  })}
                </div>
                <div className="timings-list">
                  <h4>Slowest nodes</h4>
                  {sortedTimings.length === 0 && <p className="diag-empty">—</p>}
                  {sortedTimings.map((t) => (
                    <div key={t.node_id} className="timing-row">
                      <span className="timing-row__name" title={t.node_id}>
                        {nodeKindById.get(t.node_id) ?? t.node_id}
                      </span>
                      <span className="timing-row__ms">{(t.duration_us / 1000).toFixed(2)} ms</span>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </section>
        )}
      </main>

      <FreeCADModal
        open={freeCadOpen}
        meshes={result?.meshes ?? []}
        curves={result?.curves ?? []}
        onClose={() => setFreeCadOpen(false)}
        onImportMeshes={handleImportMeshes}
      />
    </div>
  );
}
