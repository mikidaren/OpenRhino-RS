const invalidGhx = "Invalid or incomplete Grasshopper XML. Export the .ghx file again; the current blueprint was not changed.";

function decodeGhxXml(bytes: Uint8Array): string {
  const encoding = bytes[0] === 0xff && bytes[1] === 0xfe ? "utf-16le"
    : bytes[0] === 0xfe && bytes[1] === 0xff ? "utf-16be" : "utf-8";
  const source = new TextDecoder(encoding, { fatal: true }).decode(bytes);
  // Skip literal XML regions, but never send a real DTD to the browser parser.
  const markup = /<!--|<!\[CDATA\[|<\?|<!DOCTYPE\b/g;
  for (let token; (token = markup.exec(source));) {
    if (token[0] === "<!DOCTYPE") {
      throw Error("GHX document types are not supported. Export a standard Grasshopper XML (.ghx) file.");
    }
    const close = token[0] === "<!--" ? "-->" : token[0] === "<![CDATA[" ? "]]>" : "?>";
    const end = source.indexOf(close, markup.lastIndex);
    if (end === -1) throw Error(invalidGhx);
    markup.lastIndex = end + close.length;
  }
  return source;
}

/** Shared browser boundary for the File menu and Blueprint file picker/drop. */
export async function readGrasshopperFile(file: File) {
  const { parseGhFile, parseGhxString } = await import("../core/blueprint/ghImport");
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (!/\.ghx$/i.test(file.name)) return parseGhFile(bytes, file.name);

  const source = decodeGhxXml(bytes);
  // The tolerant converter can recover placeholders from truncated XML.
  // Validate before either UI can replace the working blueprint.
  const parsed = new DOMParser().parseFromString(source, "application/xml");
  if (parsed.getElementsByTagNameNS("*", "parsererror").length) {
    throw Error(invalidGhx);
  }
  return parseGhxString(source, { sourceName: file.name });
}
