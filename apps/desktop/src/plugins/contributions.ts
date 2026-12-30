import type { ComponentType } from "react";
import type { ExperimentManifest } from "./experiment";
import type { PluginManifest } from "./sdk";

export interface PanelProps {
  manifest: PluginManifest;
  run(command: string): void;
  close(): void;
}

export interface PluginPanel {
  title: string;
  load(): Promise<{ default: ComponentType<PanelProps> }>;
}

export interface ExperimentResult {
  manifest: ExperimentManifest;
  rows: readonly Readonly<Record<string, string | number | boolean | null>>[];
  /** Supply already georeferenced features. Model metres are not geographic coordinates. */
  geojson?: { type: "FeatureCollection"; features: readonly unknown[] };
  jsonld?: { "@context": unknown; "@graph": readonly unknown[] };
}

export type ExportFormat = "csv" | "json" | "geojson" | "jsonld" | "zip";
export type PluginExporter = (result: ExperimentResult) => Blob | Promise<Blob>;

export function citationDoi(value?: string) {
  if (typeof value !== "string") return undefined;
  const id = value.trim().replace(/^(?:doi:\s*|https?:\/\/(?:dx\.)?doi\.org\/)/i, "");
  return id && /^10\.\d{4,9}\/\S+$/i.test(id) ? id : undefined;
}

function tex(text: unknown) {
  const value = text == null ? "" : String(text);
  return value.replace(/\s+/g, " ").replace(/[\\{}%$#&_~^]/g, c =>
    c === "\\" ? "\\textbackslash{}" : c === "~" ? "\\textasciitilde{}" :
      c === "^" ? "\\textasciicircum{}" : "\\" + c);
}

export function bibtex(manifest: PluginManifest) {
  if (!manifest || typeof manifest !== "object") return "";
  const rawId = typeof manifest.id === "string" ? manifest.id : "";
  const prefix = rawId.replace(/[^a-zA-Z0-9-]/g, "") || "tomo";
  const citations = Array.isArray(manifest.citations) ? manifest.citations : [];
  return citations.map((citation, i) => {
    const item = typeof citation === "string" ? { label: citation } : citation;
    if (!item || typeof item !== "object") return "";
    const record = item as { label?: unknown; url?: unknown; doi?: unknown };
    const label = record.label;
    const url = typeof record.url === "string" ? record.url : undefined;
    const doi = typeof record.doi === "string" ? record.doi : undefined;
    const fields = ["title = {" + tex(label) + "}"];
    const id = citationDoi(doi) ?? citationDoi(url);
    if (id) fields.push("doi = {" + tex(id) + "}");
    if (url) fields.push("url = {" + tex(url) + "}");
    return "@misc{" + prefix + "-" + (i + 1) + ",\n  " + fields.join(",\n  ") + "\n}\n";
  }).filter(Boolean).join("\n");
}