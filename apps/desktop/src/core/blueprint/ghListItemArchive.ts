import type { PinValue } from "../../types/blueprint";

export const GH_LIST_ITEM_GUID = "59daf374-bc21-4a5e-8282-5504fb7ae9ae";
export const GH_LIST_ITEM_ORIGINAL = "TomoOriginalListItemParameterData";

export interface ArchiveNode {
  tag: string;
  attrs: Record<string, string>;
  children: ArchiveNode[];
  text: string;
}

export const archiveLabel = (node: ArchiveNode) => node.attrs.name ?? node.tag;
export const archiveEntries = (node: ArchiveNode): ArchiveNode[] =>
  node.children.flatMap(child => /^(items|chunks)$/i.test(child.tag) ? archiveEntries(child) : [child]);

const esc = (v: string) => v.replace(/&/g, "&amp;").replace(/</g, "&lt;")
  .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const attr = (name: string, value: string | undefined) =>
  value === undefined ? "" : ` ${name}="${esc(value)}"`;
const field = (node: ArchiveNode) => node.tag.toLowerCase() === "item" && node.attrs.name !== undefined;
const types: Record<string, string> = {
  "1": "gh_bool", "2": "gh_byte", "3": "gh_int32", "4": "gh_int64",
  "5": "gh_single", "6": "gh_double", "7": "gh_decimal", "9": "gh_guid", "10": "gh_string",
  "31": "gh_drawing_pointf", "35": "gh_drawing_rectanglef", "36": "gh_drawing_color", "51": "gh_point3d", "60": "gh_interval1d", "72": "gh_plane",
};
const structured: Record<string, readonly string[]> = {
  "31": ["X", "Y"], "35": ["X", "Y", "W", "H"], "51": ["X", "Y", "Z"], "60": ["A", "B"],
  "72": ["Ox", "Oy", "Oz", "Xx", "Xy", "Xz", "Yx", "Yy", "Yz"],
};
const numberedItem = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, text, children: [] });

function xmlField(node: ArchiveNode): string {
  const a = node.attrs;
  const code = a.type_code ?? a.type;
  const name = a.type_name ?? types[code];
  // The complete original remains separately archived even for an
  // unfamiliar binary datum without a known XML representation.
  if (!code || !name) return "";
  const color = code === "36" && /^#[0-9a-f]{8}$/i.test(node.text)
    ? [{ tag: "ARGB", text: node.text.slice(1).match(/../g)!.map(byte => parseInt(byte,16)).join(";") }] : undefined;
  const parts = node.children.length ? node.children : color ?? structured[code]?.map((tag, i) =>
    ({ tag, text: node.text.split(",")[i] ?? "" })) ?? [];
  const text = parts.length ? parts.map(part => /^[a-z][a-z0-9]*$/i.test(part.tag)
    ? `<${part.tag}>${esc(part.text)}</${part.tag}>` : "").join("") : esc(node.text);
  return `<item${attr("name", a.name)}${attr("index", a.index === "-1" ? undefined : a.index)} type_name="${esc(name)}" type_code="${esc(code)}">${text}</item>`;
}

export function xmlChunk(node: ArchiveNode): string {
  const entries = archiveEntries(node);
  const items = entries.filter(field).map(xmlField).filter(Boolean);
  const chunks = entries.filter(child => !field(child)).map(xmlChunk);
  return `<chunk${attr("name", archiveLabel(node))}${attr("index", node.attrs.index === "-1" ? undefined : node.attrs.index)}>` +
    (items.length ? `<items count="${items.length}">${items.join("")}</items>` : "") +
    (chunks.length ? `<chunks count="${chunks.length}">${chunks.join("")}</chunks>` : "") + "</chunk>";
}

export function readListItemParameterData(value: PinValue | undefined): ArchiveNode | undefined {
  if (value?.kind !== "String") return;
  try {
    const archive: ArchiveNode = JSON.parse(value.value);
    if (/^parameterdata$/i.test(archiveLabel(archive)) && Array.isArray(archive.children)) return archive;
  } catch {
    // Not List Item archive metadata.
  }
}

export function listItemPin(port: ArchiveNode, ordinal: number, direction: "in" | "out"): string {
  const raw = port.attrs.index;
  const slot = raw !== undefined && /^(0|[1-9]\d*)$/.test(raw) ? Number(raw) : ordinal;
  return direction === "in" ? ["list", "index", "wrap"][slot] ?? `in_${slot}` : slot === 0 ? "item" : `out_${slot}`;
}

export function listItemPortXml(
  archive: ArchiveNode,
  rewrite: (port: ArchiveNode, direction: "in" | "out", ordinal: number) =>
    { guid?: string; sources?: string[]; indexValue?: number },
): string {
  let ins = 0, outs = 0;
  const children = archiveEntries(archive).map(port => {
    const label = archiveLabel(port).toLowerCase();
    if (label !== "inputparam" && label !== "outputparam") return port;
    const direction = label === "inputparam" ? "in" : "out";
    const { guid, sources, indexValue } = rewrite(port, direction, direction === "in" ? ins++ : outs++);
    const contents = archiveEntries(port).filter(item => {
      const key = archiveLabel(item).toLowerCase();
      return !(guid && key === "instanceguid" || sources && (key === "source" || key === "sourcecount"));
    });
    if (guid) contents.push(numberedItem("InstanceGuid", "9", guid));
    if (sources) {
      contents.push(numberedItem("SourceCount", "3", String(sources.length)));
      sources.forEach((source, i) => contents.push(numberedItem("Source", "9", source, i)));
    }
    if (indexValue !== undefined) {
      const stored = contents.findIndex(item => archiveLabel(item).toLowerCase() === "persistentdata");
      if (stored >= 0) {
        const tree = contents[stored];
        const branch = archiveEntries(tree).filter(item => archiveLabel(item).toLowerCase() === "branch");
        const leaf = branch.length === 1 ? archiveEntries(branch[0]).filter(item => archiveLabel(item).toLowerCase() === "item") : [];
        const data = leaf.length === 1 ? archiveEntries(leaf[0]) : [];
        if (data.length === 1 && archiveLabel(data[0]).toLowerCase() === "number") {
          const rewriteDatum = (node: ArchiveNode): ArchiveNode => node === data[0]
            ? { ...node, attrs: { ...node.attrs, type_code:"3", type_name:"gh_int32" }, text:String(indexValue) }
            : { ...node, children:node.children.map(rewriteDatum) };
          contents[stored] = rewriteDatum(tree);
        }
      } else if (indexValue !== 0) {
        const chunk = (name: string, children: ArchiveNode[], index?: string): ArchiveNode =>
          ({tag:"chunk",attrs:{name,...(index === undefined ? {} : {index})},children,text:""});
        contents.push(chunk("PersistentData", [numberedItem("Count", "3", "1"), chunk("Branch", [
          numberedItem("Count", "3", "1"), numberedItem("Path", "10", "{0}"),
          chunk("Item", [numberedItem("number", "3", String(indexValue))], "0"),
        ], "0")]));
      }
    }
    return { ...port, children: contents };
  });
  return xmlChunk({ ...archive, children });
}
