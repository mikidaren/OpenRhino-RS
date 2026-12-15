/** Shared browser boundary for the File menu and Blueprint file picker/drop. */
export async function readGrasshopperFile(file: File) {
  const { parseGhFile, parseGhxString } = await import("../core/blueprint/ghImport");
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (!/\.ghx$/i.test(file.name)) return parseGhFile(bytes, file.name);

  const source = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  // The tolerant converter can recover placeholders from truncated XML.
  // Validate before either UI can replace the working blueprint. A GHX
  // archive does not need a DTD; do not pass one to the browser parser.
  if (/<!DOCTYPE\b/.test(source)) {
    throw Error("GHX document types are not supported. Export a standard Grasshopper XML (.ghx) file.");
  }
  const parsed = new DOMParser().parseFromString(source, "application/xml");
  if (parsed.getElementsByTagNameNS("*", "parsererror").length) {
    throw Error("Invalid or incomplete Grasshopper XML. Export the .ghx file again; the current blueprint was not changed.");
  }
  return parseGhxString(source, { sourceName: file.name });
}
