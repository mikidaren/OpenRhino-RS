import type { ExperimentResult, ExportFormat, PluginExporter } from "./contributions";

function csv(result: unknown) {
  const rows = result && typeof result === "object" && !Array.isArray(result)
    ? (result as { rows?: unknown }).rows : undefined;
  const rowList = Array.isArray(rows) ? rows : [];
  const fields = [...new Set(rowList.flatMap(row =>
    row && typeof row === "object" && !Array.isArray(row) ? Object.keys(row) : []))];
  const line = (values: unknown[]) => values.map(value => {
    const text = String(value ?? "");
    return /[",\r\n]/.test(text) ? '"' + text.replace(/"/g, '""') + '"' : text;
  }).join(",");
  const records = rowList.map(row => {
    if (!row || typeof row !== "object" || Array.isArray(row)) {
      return line(fields.map(() => null));
    }
    return line(fields.map(field =>
      Object.prototype.hasOwnProperty.call(row, field) ? (row as Record<string, unknown>)[field] : null));
  });
  return new Blob([fields.length ? [line(fields), ...records, ""].join("\r\n") : ""],
    { type: "text/csv;charset=utf-8" });
}

function json(data: unknown, type: string) {
  if (data === undefined) throw new Error("No " + type + " data supplied");
  return new Blob([JSON.stringify(data, null, 2)], { type });
}

export const researchExporters: Record<ExportFormat, PluginExporter> = {
  csv,
  json: result => json(result, "application/json"),
  geojson: result => json(result?.geojson, "application/geo+json"),
  jsonld: result => json(result?.jsonld, "application/ld+json"),
  async zip(result) {
    if (!result || typeof result !== "object") throw new Error("No experiment result supplied");
    const { zipSync } = await import("three/examples/jsm/libs/fflate.module.js");
    const files: Record<string, Uint8Array> = {
      "ExperimentManifest.json": new TextEncoder().encode(JSON.stringify(result.manifest, null, 2)),
    };
    const formats: ExportFormat[] = ["csv", "json"];
    if (result.geojson) formats.push("geojson");
    if (result.jsonld) formats.push("jsonld");
    for (const format of formats) {
      const blob = await researchExporters[format](result);
      files["results." + format] = new Uint8Array(await blob.arrayBuffer());
    }
    return new Blob([zipSync(files)], { type: "application/zip" });
  },
};