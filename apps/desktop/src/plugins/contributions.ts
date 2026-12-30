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
  const id = value?.trim().replace(/^(?:doi:\s*|https?:\/\/(?:dx\.)?doi\.org\/)/i, "");
  return id && /^10\.\d{4,9}\/\S+$/i.test(id) ? id : undefined;
}

function tex(text: string) {
  return text.replace(/\s+/g, " ").replace(/[\\{}%$#&_~^]/g, c =>
    c === "\\" ? "\\textbackslash{}" : c === "~" ? "\\textasciitilde{}" :
      c === "^" ? "\\textasciicircum{}" : "\\" + c);
}

export function bibtex(manifest: PluginManifest) {
  const prefix = manifest.id.replace(/[^a-zA-Z0-9-]/g, "") || "tomo";
  return (manifest.citations ?? []).map(({ label, url, doi }, i) => {
    const fields = ["title = {" + tex(label) + "}"];
    const id = citationDoi(doi) ?? citationDoi(url);
    if (id) fields.push("doi = {" + tex(id) + "}");
    if (url) fields.push("url = {" + tex(url) + "}");
    return "@misc{" + prefix + "-" + (i + 1) + ",\n  " + fields.join(",\n  ") + "\n}\n";
  }).join("\n");
}
