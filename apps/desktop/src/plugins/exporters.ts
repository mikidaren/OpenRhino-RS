import type { ExperimentResult, ExportFormat, PluginExporter } from "./contributions";

function csv({ rows }: ExperimentResult) {
  const fields = [...new Set(rows.flatMap(row => Object.keys(row)))];
  const line = (values: unknown[]) => values.map(value => {
    const text = String(value ?? "");
    return /[",\r\n]/.test(text) ? '"' + text.replace(/"/g, '""') + '"' : text;
  }).join(",");
  const records = rows.map(row => line(fields.map(field =>
    Object.prototype.hasOwnProperty.call(row, field) ? row[field] : null)));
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
  geojson: result => json(result.geojson, "application/geo+json"),
  jsonld: result => json(result.jsonld, "application/ld+json"),
  async zip(result) {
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
