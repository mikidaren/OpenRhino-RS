import { bibtex } from "../plugins/contributions";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { ExternalLink, Puzzle, Trash2, Upload, X } from "lucide-react";
import { pluginRegistry } from "../plugins/sdk";
import type { Tomo3DPlugin, PluginRegistry } from "../plugins/sdk";

import { domain, domains, matches, runnable } from "../plugins/ui/catalog";
import type { RunStudy } from "../plugins/study";
import "../plugins/ui/workbench.css";

const Workbench = lazy(() => import("../plugins/ui/Workbench"));

export interface PluginManagerModalProps {
  open: boolean;
  onClose: () => void;
  /** Run a Rhino command by name (generators). */
  onRunCommand?: (command: string) => void;
  onStudy?: RunStudy;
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
  onStudy,
  registry = pluginRegistry,
}: PluginManagerModalProps) {
  const [selection, select] = useState<{ id: string; command: string }>();
  const [query, search] = useState("");
  const [category, filter] = useState("");
  const [plugins, setPlugins] = useState<Tomo3DPlugin[]>(registry.list());
  const [enabledIds, setEnabledIds] = useState<string[]>(registry.enabledIds());
  const [errorText, setErrorText] = useState<string>("");
  const [noticeText, setNoticeText] = useState<string>("");
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!open) return undefined;
    const prev = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.isComposing) {
        e.stopPropagation();
        e.preventDefault();
        onCloseRef.current();
      }
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      prev?.focus?.({ preventScroll: true });
    };
  }, [open]);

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
    void import("../plugins/officialPlugins")
      .then(async ({ ensureOfficialPlugins }) => {
        if (cancelled) return;
        const { failedIds } = await ensureOfficialPlugins(registry);
        if (!cancelled && failedIds.length > 0) {
          setErrorText(`Failed to load official plugins: ${failedIds.join(", ")}`);
        }
      })
      .catch(err => { if (!cancelled) setErrorText(String(err)); });
    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, [open, registry]);

  if (!open) return null;

  const active = selection && enabledIds.includes(selection.id) ? registry.get(selection.id) : undefined;
  const visible = plugins.filter(plugin => matches(plugin, query, category));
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
            <div style={{ fontSize: 16, fontWeight: 600 }}>科研插件中心 <span style={{ color: "#8b98ab", fontSize: 13 }}>Plug-in Manager</span></div>
            <div style={{ fontSize: 12, color: "#8b98ab" }}>
              已启用 {enabledIds.length} / {plugins.length} · {active ? "科研工作台" : "搜索、管理与运行实验"}
            </div>
          </div>
          <button type="button" onClick={onClose} aria-label="Close plug-in manager" style={{ background: "transparent", border: "1px solid #39424f", borderRadius: 6, color: "#e6ebf2", cursor: "pointer", padding: 5, display: "flex" }}>
            <X size={15} />
          </button>
        </div>

        {active && selection ? (
          <Suspense fallback={<p role="status">加载工作台…</p>}>
            <Workbench key={active.manifest.id} plugin={active} initial={selection.command}
              study={onStudy} registry={registry} run={run} close={() => select(undefined)} />
          </Suspense>
        ) : <>
        <div className="plugin-tools" style={{ display: "flex", flexWrap: "wrap", gap: 8, padding: "12px 18px", borderBottom: "1px solid #2c333e" }}>
          <input type="search" aria-label="搜索插件" placeholder="搜索名称、命令、节点或 DOI" style={{ flex: 1, minWidth: 180 }}
            value={query} onChange={event => search(event.target.value)} />
          <select aria-label="研究领域" value={category} onChange={event => filter(event.target.value)}>
            <option value="">全部领域</option>
            {domains.map(item => <option key={item}>{item}</option>)}
          </select>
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
          {visible.length === 0 ? (
            <p style={{ color: "#8b98ab", fontSize: 13 }}>{plugins.length ? "没有匹配的插件" : "正在加载插件…"}</p>
          ) : null}
          {visible.map((plugin) => {
            const m = plugin.manifest;
            const enabled = enabledIds.includes(m.id);
            const actions = runnable(registry, plugin);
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
                    <span style={chipStyle}>{domain(plugin)}</span>
                    {m.solverBackend && <span style={chipStyle}>{m.solverBackend}</span>}
                    <span style={chipStyle}>v{m.version}</span>
                    <span style={chipStyle} title="Contributed commands">{commandCount} command{commandCount === 1 ? "" : "s"}</span>
                    <span style={chipStyle} title="Contributed blueprint nodes">{nodeCount} node{nodeCount === 1 ? "" : "s"}</span>
                  </div>
                  <div style={{ fontSize: 11, color: "#7d8a9c", marginTop: 2 }}>
                    {m.id}{m.author ? ` · ${m.author}` : ""}
                  </div>
                  {m.description ? <p style={{ fontSize: 12.5, color: "#aeb9c8", margin: "6px 0 0", lineHeight: 1.45 }}>{m.description}</p> : null}
                  <div style={{ display: "flex", flexWrap: "wrap", gap: 5, marginTop: 8 }}>
                    {(m.commands ?? []).map(cmd => actions.includes(cmd)
                      ? <button key={cmd} type="button" title={`cmd: ${cmd}`} style={{ ...chipStyle, padding: "4px 9px", cursor: "pointer", color: "#91d8d2" }}
                          onClick={() => select({ id: m.id, command: cmd })}>{cmd}</button>
                      : badge(cmd))}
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
                  {m.citations?.length ? (
                    <button type="button" onClick={async () => {
                      const { downloadProject } = await import("../app/projectPersistence");
                      downloadProject(new Blob([bibtex(m)], { type: "application/x-bibtex" }), m.id + ".bib");
                    }}>BibTeX ↓</button>
                  ) : null}
                  {m.homepage ? (
                    <div style={{ marginTop: 6, fontSize: 12 }}>
                      <a href={m.homepage} target="_blank" rel="noreferrer" style={{ color: "#8fb8dd", textDecoration: "none", display: "inline-flex", alignItems: "center", gap: 4 }}>
                        Homepage <ExternalLink size={11} />
                      </a>
                    </div>
                  ) : null}
                  {enabled && (actions.length > 0 || Object.keys(registry.panels(m.id)).length > 0) && (
                    <div className="plugin-tools" style={{ marginTop: 10, fontSize: 12 }}>
                      <button type="button" onClick={() => select({ id: m.id, command: actions[0] ?? "" })}>打开工作台 →</button>
                      <span style={{ marginLeft: 12, color: "#aeb9c8" }}>{plugin.selfCheck ? "可运行物理自检" : "未提供物理自检"}</span>
                    </div>
                  )}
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
        </>}
      </div>
    </div>
  );
}

export default PluginManagerModal;
