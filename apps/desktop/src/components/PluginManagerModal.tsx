import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { ExternalLink, Puzzle, Trash2, Upload, X, Zap } from "lucide-react";
import { pluginRegistry } from "../plugins/sdk";
import type { OpenRhinoPlugin, PluginRegistry } from "../plugins/sdk";

/*
 * Rhino 9-style Plug-in Manager (Wave Q-24B, LAZY-LOADED from App.tsx so it
 * stays out of the entry chunk):
 *   - enable/disable toggles (hot — take effect immediately, persisted)
 *   - academic citation links, contributed node & command badges
 *   - 1-click generators and research showcases
 *   - Import Custom Plugin (.json)
 */

export interface PluginManagerModalProps {
  open: boolean;
  onClose: () => void;
  /** Run a Rhino command by name (generators / showcases). */
  onRunCommand?: (command: string) => void;
  onGenerateCommercialCluster?: () => void;
  onGenerateCommercialFloorplan?: () => void;
  onLoadShowcase?: (showcaseId: string) => void;
  registry?: PluginRegistry;
}

const overlayStyle: CSSProperties = {
  position: "fixed",
  inset: 0,
  background: "rgba(8,10,14,0.62)",
  zIndex: 120,
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
};

const panelStyle: CSSProperties = {
  width: "min(860px, 94vw)",
  maxHeight: "88vh",
  overflowY: "auto",
  background: "#171b21",
  color: "#e6ebf2",
  border: "1px solid #2c333e",
  borderRadius: 10,
  boxShadow: "0 18px 60px rgba(0,0,0,0.55)",
  fontFamily: "Segoe UI, system-ui, sans-serif",
};

const chipStyle: CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 4,
  padding: "1px 8px",
  borderRadius: 999,
  border: "1px solid #39424f",
  background: "#20262f",
  fontSize: 11,
  color: "#aeb9c8",
  whiteSpace: "nowrap",
};

function badge(text: string, title?: string): React.ReactNode {
  return (
    <span key={text} style={chipStyle} title={title ?? text}>
      {text}
    </span>
  );
}

export function PluginManagerModal({
  open,
  onClose,
  onRunCommand,
  onGenerateCommercialCluster,
  onGenerateCommercialFloorplan,
  onLoadShowcase,
  registry = pluginRegistry,
}: PluginManagerModalProps) {
  const [plugins, setPlugins] = useState<OpenRhinoPlugin[]>(registry.list());
  const [enabledIds, setEnabledIds] = useState<string[]>(registry.enabledIds());
  const [errorText, setErrorText] = useState<string>("");
  const [noticeText, setNoticeText] = useState<string>("");
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return undefined;
    setPlugins(registry.list());
    setEnabledIds(registry.enabledIds());
    const unsubscribe = registry.subscribe((snap) => {
      setPlugins(snap.plugins);
      setEnabledIds(snap.enabledIds);
    });
    // Make sure the official packages are registered so their badges show.
    let cancelled = false;
    void import("../plugins/mitUnaPlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.mitUnaPlugin);
      })
      .catch(() => undefined);
    void import("../plugins/uclSpaceSyntaxPlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.uclSpaceSyntaxPlugin);
      })
      .catch(() => undefined);
    void import("../plugins/urbanMicroclimatePlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.urbanMicroclimatePlugin);
      })
      .catch(() => undefined);
    void import("../plugins/buildingCodePlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.buildingCodePlugin);
      })
      .catch(() => undefined);
    void import("../plugins/structuralKarambaPlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.structuralKarambaPlugin);
      })
      .catch(() => undefined);
    void import("../plugins/acousticsOdeonPlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.acousticsOdeonPlugin);
      })
      .catch(() => undefined);
    void import("../plugins/urban15MinCityPlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.urban15MinPlugin);
      })
      .catch(() => undefined);
    void import("../plugins/adaptiveFacadeRoboticsPlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.adaptiveFacadeRoboticsPlugin);
      })
      .catch(() => undefined);
    void import("../plugins/crowdPedsimPlugin")
      .then((mod) => {
        if (!cancelled) registry.register(mod.crowdPedsimPlugin);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, [open, registry]);

  if (!open) return null;

  const run = (command: string) => {
    onClose();
    onRunCommand?.(command);
  };

  const handleToggle = (id: string) => {
    registry.toggle(id);
  };

  const handleImportFile = async (file: File) => {
    setErrorText("");
    setNoticeText("");
    try {
      const text = await file.text();
      const plugin = registry.importManifestJson(text);
      setNoticeText(`Imported "${plugin.manifest.name}" (${plugin.manifest.id}). Hot-enabled immediately.`);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRemove = (id: string) => {
    registry.unregister(id);
  };

  return (
    <div style={overlayStyle} role="dialog" aria-modal="true" aria-label="Plug-in Manager 插件管理器" data-testid="plugin-manager-modal" onClick={onClose}>
      <div style={panelStyle} onClick={(e) => e.stopPropagation()}>
        <div style={{ display: "flex", alignItems: "center", gap: 10, padding: "14px 18px", borderBottom: "1px solid #2c333e" }}>
          <Puzzle size={18} color="#f2b84b" />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontSize: 16, fontWeight: 600 }}>Plug-in Manager <span style={{ color: "#8b98ab", fontSize: 13 }}>插件管理器</span></div>
            <div style={{ fontSize: 12, color: "#8b98ab" }}>
              Rhino 9 plug-ins · {enabledIds.length} of {plugins.length} enabled · toggles are hot (no restart) and persisted
            </div>
          </div>
          <button type="button" onClick={onClose} aria-label="Close plug-in manager" style={{ background: "transparent", border: "1px solid #39424f", borderRadius: 6, color: "#e6ebf2", cursor: "pointer", padding: 5, display: "flex" }}>
            <X size={15} />
          </button>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: 8, padding: "12px 18px", borderBottom: "1px solid #2c333e" }}>
          <button
            type="button"
            data-testid="plugin-generate-commercial-cluster"
            onClick={() => (onGenerateCommercialCluster ? (onClose(), onGenerateCommercialCluster()) : run("CommercialCluster"))}
            style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#8a5a22", color: "#fff", border: "1px solid #b07d35", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
          >
            <Zap size={14} /> Generate Commercial Cluster
          </button>
          <button
            type="button"
            data-testid="plugin-generate-commercial-floorplan"
            onClick={() => (onGenerateCommercialFloorplan ? (onClose(), onGenerateCommercialFloorplan()) : run("CommercialFloorplan"))}
            style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#1d4d66", color: "#fff", border: "1px solid #2f7496", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
          >
            <Zap size={14} /> Generate Commercial Floorplan
          </button>
          <button
            type="button"
            data-testid="plugin-load-research-showcase"
            onClick={() => (onLoadShowcase ? (onClose(), onLoadShowcase("commercial_cluster")) : run("ShowcaseCommercialCluster"))}
            style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
          >
            Load Research Showcase
          </button>
          <button
            type="button"
            data-testid="plugin-load-floorplan-showcase"
            onClick={() => (onLoadShowcase ? (onClose(), onLoadShowcase("commercial_floorplan")) : run("ShowcaseCommercialFloorplan"))}
            style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
          >
            Load Research Showcase (Mall Floorplan)
          </button>
          <button
            type="button"
            data-testid="plugin-generate-solar-courtyard"
            onClick={() => run("SolarCourtyard")}
            style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#7a4a12", color: "#fff", border: "1px solid #b07d35", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
          >
            <Zap size={14} /> Generate Solar Courtyard
          </button>
          <button
            type="button"
            data-testid="plugin-load-solar-courtyard-showcase"
            onClick={() => (onLoadShowcase ? (onClose(), onLoadShowcase("solar_courtyard")) : run("ShowcaseSolarCourtyard"))}
            style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
          >
            Load Research Showcase (Solar Courtyard)
          </button>
          <button
            type="button"
            data-testid="plugin-import-custom"
            onClick={() => fileInputRef.current?.click()}
            style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px dashed #4a5566", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
          >
            <Upload size={14} /> Import Custom Plugin (.json)
          </button>
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,application/json"
            style={{ display: "none" }}
            aria-label="Import custom plug-in manifest (.json)"
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) void handleImportFile(file);
            }}
          />
        </div>

        {errorText ? (
          <div role="alert" style={{ margin: "10px 18px 0", padding: "8px 12px", borderRadius: 6, background: "#3a1d1d", color: "#ffb4a2", fontSize: 12 }}>
            {errorText}
          </div>
        ) : null}
        {noticeText ? (
          <div role="status" style={{ margin: "10px 18px 0", padding: "8px 12px", borderRadius: 6, background: "#1d3524", color: "#a8e6b0", fontSize: 12 }}>
            {noticeText}
          </div>
        ) : null}

        <div style={{ padding: "6px 18px 18px" }}>
          {plugins.length === 0 ? (
            <p style={{ color: "#8b98ab", fontSize: 13 }}>No plug-ins registered yet. Official packages load on first use.</p>
          ) : null}
          {plugins.map((plugin) => {
            const m = plugin.manifest;
            const enabled = enabledIds.includes(m.id);
            const nodeCount = m.nodes?.length ?? 0;
            const commandCount = m.commands?.length ?? 0;
            return (
              <div
                key={m.id}
                data-testid={`plugin-row-${m.id}`}
                style={{ display: "flex", gap: 14, padding: "14px 0", borderBottom: "1px solid #232a34", opacity: enabled ? 1 : 0.55 }}
              >
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 8 }}>
                    <span style={{ fontSize: 15, fontWeight: 600 }}>{m.name}</span>
                    <span style={chipStyle}>{m.kind === "official" ? "Official" : "Custom"}</span>
                    <span style={chipStyle}>v{m.version}</span>
                    <span style={chipStyle} title="Contributed commands">{commandCount} command{commandCount === 1 ? "" : "s"}</span>
                    <span style={chipStyle} title="Contributed blueprint nodes">{nodeCount} node{nodeCount === 1 ? "" : "s"}</span>
                  </div>
                  <div style={{ fontSize: 11, color: "#7d8a9c", marginTop: 2 }}>
                    {m.id}{m.author ? ` · ${m.author}` : ""}
                  </div>
                  {m.description ? <p style={{ fontSize: 12.5, color: "#aeb9c8", margin: "6px 0 0", lineHeight: 1.45 }}>{m.description}</p> : null}
                  <div style={{ display: "flex", flexWrap: "wrap", gap: 5, marginTop: 8 }}>
                    {(m.commands ?? []).map((cmd) => badge(`cmd: ${cmd}`, `Rhino command ${cmd}`))}
                    {(m.nodes ?? []).map((node) => badge(`node: ${node}`, `Blueprint node ${node}`))}
                  </div>
                  {(m.citations ?? []).length > 0 ? (
                    <ul style={{ margin: "10px 0 0", paddingLeft: 16, fontSize: 12, color: "#8fb8dd" }}>
                      {(m.citations ?? []).map((citation, i) => (
                        <li key={`${citation.label}-${i}`} style={{ marginTop: 3 }}>
                          {citation.url ? (
                            <a href={citation.url} target="_blank" rel="noreferrer" style={{ color: "#8fb8dd", textDecoration: "none", display: "inline-flex", alignItems: "center", gap: 4 }}>
                              {citation.label} <ExternalLink size={11} />
                            </a>
                          ) : (
                            citation.label
                          )}
                        </li>
                      ))}
                    </ul>
                  ) : null}
                  {m.homepage ? (
                    <div style={{ marginTop: 6, fontSize: 12 }}>
                      <a href={m.homepage} target="_blank" rel="noreferrer" style={{ color: "#8fb8dd", textDecoration: "none", display: "inline-flex", alignItems: "center", gap: 4 }}>
                        Homepage <ExternalLink size={11} />
                      </a>
                    </div>
                  ) : null}
                  {m.id === "urban-microclimate" ? (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 10 }}>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-solar-courtyard"
                        onClick={() => { onClose(); onRunCommand?.("SolarCourtyard"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#7a4a12", color: "#fff", border: "1px solid #b07d35", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Solar Courtyard
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-load-solar-courtyard-showcase"
                        onClick={() => { onClose(); (onLoadShowcase ? onLoadShowcase("solar_courtyard") : onRunCommand?.("ShowcaseSolarCourtyard")); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        Load Research Showcase (Solar Courtyard)
                      </button>
                    </div>
                  ) : null}
                  {m.id === "building-code-egress" ? (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 10 }}>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-tower-core-plan"
                        onClick={() => { onClose(); onRunCommand?.("TowerCorePlan"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#334155", color: "#fff", border: "1px solid #64748b", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Tower Core Floorplan
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-parking-garage"
                        onClick={() => { onClose(); onRunCommand?.("ParkingLayout"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#334155", color: "#fff", border: "1px solid #64748b", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Parking Garage
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-load-tower-core-showcase"
                        onClick={() => { onClose(); (onLoadShowcase ? onLoadShowcase("tower_core_plan") : onRunCommand?.("ShowcaseTowerCorePlan")); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        Load Research Showcase (Tower Core)
                      </button>
                    </div>
                  ) : null}
                  {m.id === "structural-karamba" ? (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 10 }}>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-funicular-vault"
                        onClick={() => { onClose(); onRunCommand?.("FunicularVault"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#5b4a2e", color: "#fff", border: "1px solid #8f7548", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Funicular Vault
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-timber-gridshell"
                        onClick={() => { onClose(); onRunCommand?.("TimberGridshell"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#5b4a2e", color: "#fff", border: "1px solid #8f7548", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Timber Gridshell
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-load-funicular-vault-showcase"
                        onClick={() => { onClose(); (onLoadShowcase ? onLoadShowcase("funicular_vault") : onRunCommand?.("ShowcaseFunicularVault")); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        Load Research Showcase (Funicular Vault)
                      </button>
                    </div>
                  ) : null}
                  {m.id === "acoustics-odeon" ? (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 10 }}>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-concert-hall"
                        onClick={() => { onClose(); onRunCommand?.("ConcertHall"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#334155", color: "#fff", border: "1px solid #64748b", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Concert Hall
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-acoustic-canopy"
                        onClick={() => { onClose(); onRunCommand?.("AcousticCanopy"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#334155", color: "#fff", border: "1px solid #64748b", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Acoustic Canopy
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-load-concert-hall-showcase"
                        onClick={() => { onClose(); (onLoadShowcase ? onLoadShowcase("concert_hall_acoustics") : onRunCommand?.("ShowcaseConcertHallAcoustics")); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        Load Research Showcase (Concert Hall)
                      </button>
                    </div>
                  ) : null}
                  {m.id === "urban-15min-city" ? (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 10 }}>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-tod-masterplan"
                        onClick={() => { onClose(); onRunCommand?.("TodMasterplan"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#1d4d66", color: "#fff", border: "1px solid #2f7496", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate TOD 15-Min Masterplan
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-transit-corridor"
                        onClick={() => { onClose(); onRunCommand?.("TransitCorridor"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#1d4d66", color: "#fff", border: "1px solid #2f7496", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Transit Corridor
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-load-fifteen-min-showcase"
                        onClick={() => { onClose(); (onLoadShowcase ? onLoadShowcase("fifteen_min_district") : onRunCommand?.("ShowcaseFifteenMinDistrict")); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        Load Research Showcase (15-Min City)
                      </button>
                    </div>
                  ) : null}
                  {m.id === "adaptive-facade-robotics" ? (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 10 }}>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-kinetic-facade"
                        onClick={() => { onClose(); onRunCommand?.("KineticOrigamiFacade"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#1d4d66", color: "#fff", border: "1px solid #2f7496", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Kinetic Origami Facade
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-timber-pavilion"
                        onClick={() => { onClose(); onRunCommand?.("RoboticTimberPavilion"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#1d4d66", color: "#fff", border: "1px solid #2f7496", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Robotic Timber Pavilion
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-load-kinetic-facade-showcase"
                        onClick={() => { onClose(); (onLoadShowcase ? onLoadShowcase("kinetic_facade_tower") : onRunCommand?.("ShowcaseKineticFacadeTower")); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        Load Research Showcase (Kinetic Facade)
                      </button>
                    </div>
                  ) : null}
                  {m.id === "crowd-pedsim" ? (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 10 }}>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-transit-concourse"
                        onClick={() => { onClose(); onRunCommand?.("TransitConcourse"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#1d4d66", color: "#fff", border: "1px solid #2f7496", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Transit Concourse Hub
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-generate-stadium-bowl"
                        onClick={() => { onClose(); onRunCommand?.("StadiumVomitory"); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#1d4d66", color: "#fff", border: "1px solid #2f7496", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        <Zap size={14} /> Generate Stadium Vomitory Bowl
                      </button>
                      <button
                        type="button"
                        data-testid="plugin-card-load-concourse-crowd-showcase"
                        onClick={() => { onClose(); (onLoadShowcase ? onLoadShowcase("transit_concourse_crowd") : onRunCommand?.("ShowcaseTransitConcourseCrowd")); }}
                        style={{ display: "inline-flex", alignItems: "center", gap: 6, background: "#20262f", color: "#e6ebf2", border: "1px solid #39424f", borderRadius: 6, padding: "7px 12px", fontSize: 13, cursor: "pointer" }}
                      >
                        Load Research Showcase (Transit Crowd)
                      </button>
                    </div>
                  ) : null}
                </div>
                <div style={{ display: "flex", flexDirection: "column", alignItems: "flex-end", gap: 8 }}>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={enabled}
                    aria-label={`${enabled ? "Disable" : "Enable"} ${m.name}`}
                    data-testid={`plugin-toggle-${m.id}`}
                    onClick={() => handleToggle(m.id)}
                    style={{
                      width: 46,
                      height: 24,
                      borderRadius: 999,
                      border: "1px solid #39424f",
                      background: enabled ? "#3e7d46" : "#2a313b",
                      position: "relative",
                      cursor: "pointer",
                      padding: 0,
                    }}
                  >
                    <span
                      style={{
                        position: "absolute",
                        top: 2,
                        left: enabled ? 24 : 2,
                        width: 18,
                        height: 18,
                        borderRadius: "50%",
                        background: "#fff",
                        transition: "left 120ms ease",
                      }}
                    />
                  </button>
                  <span style={{ fontSize: 11, color: enabled ? "#7fc48a" : "#7d8a9c" }}>{enabled ? "Enabled" : "Disabled"}</span>
                  {m.kind === "custom" ? (
                    <button
                      type="button"
                      data-testid={`plugin-remove-${m.id}`}
                      onClick={() => handleRemove(m.id)}
                      aria-label={`Remove ${m.name}`}
                      style={{ display: "inline-flex", alignItems: "center", gap: 4, background: "transparent", border: "1px solid #39424f", borderRadius: 6, color: "#ffb4a2", fontSize: 11, cursor: "pointer", padding: "3px 8px" }}
                    >
                      <Trash2 size={12} /> Remove
                    </button>
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

export default PluginManagerModal;
