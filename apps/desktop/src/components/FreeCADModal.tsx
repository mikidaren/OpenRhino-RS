import { useCallback, useEffect, useState } from "react";
import {
  CheckCircle2,
  Download,
  FolderOpen,
  RefreshCw,
  Rocket,
  Upload,
  Wrench,
  X,
} from "lucide-react";
import {
  exportIges,
  exportObj,
  exportStep,
  getFreeCadStatus,
  importCad,
  installFreeCadMacro,
  syncToFreeCad,
} from "../api/bridge";
import type {
  CurveData,
  FreeCadInstall,
  SyncReport,
  TriMeshData,
} from "../types/blueprint";

export interface FreeCADModalProps {
  open: boolean;
  meshes: TriMeshData[];
  curves: CurveData[];
  onClose: () => void;
  onImportMeshes?: (meshes: TriMeshData[]) => void;
}

type BusyAction = "status" | "sync" | "macro" | "step" | "iges" | "obj" | "import" | null;

interface Feedback {
  kind: "success" | "error" | "info";
  text: string;
}

function ensureExt(path: string, ext: string): string {
  const clean = path.trim();
  if (!clean) return `openrhino_export${ext}`;
  return clean.toLowerCase().endsWith(ext) ? clean : `${clean}${ext}`;
}

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export default function FreeCADModal({
  open,
  meshes,
  curves,
  onClose,
  onImportMeshes,
}: FreeCADModalProps) {
  const [status, setStatus] = useState<FreeCadInstall | null>(null);
  const [customPath, setCustomPath] = useState("");
  const [launchGui, setLaunchGui] = useState(false);
  const [exportName, setExportName] = useState("openrhino_export");
  const [importPath, setImportPath] = useState("");
  const [busy, setBusy] = useState<BusyAction>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [lastSync, setLastSync] = useState<SyncReport | null>(null);
  const [lastExportPath, setLastExportPath] = useState<string | null>(null);

  const refreshStatus = useCallback(async (pathOverride?: string) => {
    setBusy("status");
    try {
      const s = await getFreeCadStatus((pathOverride ?? customPath).trim() || undefined);
      setStatus(s);
      return s;
    } catch (e) {
      setFeedback({ kind: "error", text: `Could not probe FreeCAD: ${errText(e)}` });
      return null;
    } finally {
      setBusy(null);
    }
  }, [customPath]);

  useEffect(() => {
    if (open) {
      setFeedback(null);
      void refreshStatus();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const runSync = async () => {
    setBusy("sync");
    setFeedback({ kind: "info", text: "Writing STEP and handing off to FreeCAD…" });
    try {
      const report = await syncToFreeCad(
        meshes,
        curves,
        customPath.trim() || undefined,
        launchGui,
      );
      setLastSync(report);
      setFeedback({
        kind: report.ok ? "success" : "error",
        text: report.ok
          ? `Live sync complete (${report.method}) — ${report.step_path}`
          : `Sync finished with issues: ${report.message}`,
      });
    } catch (e) {
      setFeedback({ kind: "error", text: `FreeCAD sync failed: ${errText(e)}` });
    } finally {
      setBusy(null);
    }
  };

  const runMacro = async () => {
    setBusy("macro");
    try {
      const dir = await installFreeCadMacro();
      setFeedback({ kind: "success", text: `OpenRhinoLiveSync.FCMacro installed to ${dir}` });
      void refreshStatus();
    } catch (e) {
      setFeedback({ kind: "error", text: `Macro install failed: ${errText(e)}` });
    } finally {
      setBusy(null);
    }
  };

  const runExport = async (kind: "step" | "iges" | "obj") => {
    setBusy(kind);
    try {
      const path =
        kind === "step"
          ? await exportStep(meshes, curves, ensureExt(exportName, ".step"))
          : kind === "iges"
            ? await exportIges(meshes, curves, ensureExt(exportName, ".iges"))
            : await exportObj(meshes, ensureExt(exportName, ".obj"));
      setLastExportPath(path);
      setFeedback({ kind: "success", text: `Exported ${kind.toUpperCase()} to ${path}` });
    } catch (e) {
      setFeedback({ kind: "error", text: `Export failed: ${errText(e)}` });
    } finally {
      setBusy(null);
    }
  };

  const runImport = async () => {
    if (!importPath.trim()) {
      setFeedback({ kind: "error", text: "Enter a CAD file path to import (STEP / IGES / FCStd / OBJ)." });
      return;
    }
    setBusy("import");
    try {
      const imported = await importCad(importPath.trim(), customPath.trim() || undefined);
      setFeedback({
        kind: "success",
        text: `Imported ${imported.length} mesh${imported.length === 1 ? "" : "es"} from ${importPath.trim()}`,
      });
      onImportMeshes?.(imported);
    } catch (e) {
      setFeedback({ kind: "error", text: `Import failed: ${errText(e)}` });
    } finally {
      setBusy(null);
    }
  };

  const noGeometry = meshes.length === 0 && curves.length === 0;
  const found = status?.found === true;

  return (
    <div className="fc-overlay" onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="fc-modal" role="dialog" aria-modal="true" aria-label="FreeCAD integration">
        <div className="fc-modal__header">
          <div>
            <h2>FreeCAD Live Bridge</h2>
            <p>STEP AP214 / IGES exchange and one-click sync to a running FreeCAD session.</p>
          </div>
          <button type="button" className="fc-icon-btn" onClick={onClose} aria-label="Close">
            <X size={16} />
          </button>
        </div>

        {/* ---- Install status ---- */}
        <section className="fc-card">
          <div className="fc-card__head">
            <span className={`fc-badge${status === null ? " is-unknown" : found ? " is-found" : " is-missing"}`}>
              {busy === "status" ? "Probing…" : status === null ? "Unknown" : found ? "FreeCAD Found" : "FreeCAD Not Found"}
            </span>
            <button
              type="button"
              className="fc-btn fc-btn--ghost"
              disabled={busy !== null}
              onClick={() => void refreshStatus()}
            >
              <RefreshCw size={13} className={busy === "status" ? "spin" : undefined} /> Re-check
            </button>
          </div>
          <dl className="fc-status-grid">
            <dt>FreeCADCmd.exe</dt>
            <dd>{status?.freecad_cmd ?? "— not located —"}</dd>
            <dt>FreeCAD GUI</dt>
            <dd>{status?.freecad_gui ?? "— not located —"}</dd>
            <dt>Version</dt>
            <dd>{status?.version ?? "—"}</dd>
            <dt>Macro folder</dt>
            <dd>{status?.macro_dir ?? "—"}</dd>
          </dl>
          <label className="fc-field">
            <span>Custom FreeCADCmd.exe path (override)</span>
            <input
              type="text"
              value={customPath}
              onChange={(e) => setCustomPath(e.target.value)}
              placeholder="C:\\Program Files\\FreeCAD 1.0\\bin\\FreeCADCmd.exe"
              spellCheck={false}
            />
          </label>
          {!found && status !== null && (
            <p className="fc-hint">
              FreeCAD was not found automatically. Exports still work (pure-Rust STEP/IGES/OBJ writers);
              set the override path above, or install FreeCAD and press Re-check.
            </p>
          )}
        </section>

        {/* ---- Sync + macro ---- */}
        <section className="fc-card">
          <div className="fc-actions">
            <button type="button" className="fc-btn fc-btn--primary" disabled={busy !== null || noGeometry} onClick={() => void runSync()}>
              <Rocket size={14} /> {busy === "sync" ? "Syncing…" : "Sync Live STEP to FreeCAD"}
            </button>
            <label className="fc-check">
              <input type="checkbox" checked={launchGui} onChange={(e) => setLaunchGui(e.target.checked)} />
              Launch FreeCAD GUI
            </label>
            <button type="button" className="fc-btn" disabled={busy !== null} onClick={() => void runMacro()}>
              <Wrench size={14} /> {busy === "macro" ? "Installing…" : "Install OpenRhinoLiveSync.FCMacro"}
            </button>
          </div>
          <p className="fc-hint">
            Sync writes a STEP AP214 file ({meshes.length} meshes · {curves.length} curves), then drives
            FreeCADCmd through the OpenRhinoLiveSync macro so the model opens (or live-reloads) in FreeCAD.
          </p>
          {lastSync && (
            <div className={`fc-report${lastSync.ok ? " is-ok" : " is-err"}`}>
              <strong>
                {lastSync.ok ? <CheckCircle2 size={14} /> : <X size={14} />} {lastSync.method} — {lastSync.message}
              </strong>
              <span className="fc-report__path">{lastSync.step_path}</span>
              {(lastSync.stdout || lastSync.stderr) && (
                <details>
                  <summary>FreeCAD console output</summary>
                  <pre>{[lastSync.stdout, lastSync.stderr].filter(Boolean).join("\n")}</pre>
                </details>
              )}
            </div>
          )}
        </section>

        {/* ---- Export / import ---- */}
        <section className="fc-card">
          <label className="fc-field">
            <span>Export file name / path</span>
            <input
              type="text"
              value={exportName}
              onChange={(e) => setExportName(e.target.value)}
              placeholder="openrhino_export  (relative names go to the OS temp exports folder in Tauri)"
              spellCheck={false}
            />
          </label>
          <div className="fc-actions">
            <button type="button" className="fc-btn" disabled={busy !== null || noGeometry} onClick={() => void runExport("step")}>
              <Download size={14} /> Export STEP AP214
            </button>
            <button type="button" className="fc-btn" disabled={busy !== null || noGeometry} onClick={() => void runExport("iges")}>
              <Download size={14} /> Export IGES
            </button>
            <button type="button" className="fc-btn" disabled={busy !== null || noGeometry} onClick={() => void runExport("obj")}>
              <Download size={14} /> Export OBJ
            </button>
          </div>
          {lastExportPath && <p className="fc-path">Last export: {lastExportPath}</p>}

          <label className="fc-field">
            <span>Import CAD file (STEP / IGES / FCStd / OBJ)</span>
            <input
              type="text"
              value={importPath}
              onChange={(e) => setImportPath(e.target.value)}
              placeholder="C:\\models\\part.step"
              spellCheck={false}
            />
          </label>
          <div className="fc-actions">
            <button type="button" className="fc-btn" disabled={busy !== null} onClick={() => void runImport()}>
              <Upload size={14} /> {busy === "import" ? "Importing…" : "Import CAD File"}
            </button>
            <span className="fc-hint fc-hint--inline">
              <FolderOpen size={12} /> Imported meshes are appended to the viewport scene.
            </span>
          </div>
        </section>

        {feedback && (
          <div className={`fc-feedback is-${feedback.kind}`} role="status">
            {feedback.text}
          </div>
        )}
      </div>
    </div>
  );
}
