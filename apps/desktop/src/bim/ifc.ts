import type { Floor, Semantic } from "./index";

// Read display labels only, after native validation. Never infer a body by name
// or row order. Quoted SPF text may contain commas, semicolons and doubled quotes.
function label(s = "") {
  return s.startsWith("'")
    ? s
        .slice(1, -1)
        .replace(/''/g, "'")
        .replace(
          /\\X(2|4)\\([0-9A-F]+)\\X0\\/gi,
          (_, width: string, hex: string) => {
            const size = Number(width) * 2;
            let out = "";
            for (let i = 0; i < hex.length; i += size)
              out += String.fromCodePoint(parseInt(hex.slice(i, i + size), 16));
            return out;
          },
        )
    : "";
}
function split(s: string) {
  let depth = 0,
    quote = false,
    start = 0;
  const fields: string[] = [];
  for (let i = 0; i < s.length; i++) {
    if (s[i] === "'") {
      if (quote && s[i + 1] === "'") {
        i++;
        continue;
      }
      quote = !quote;
      continue;
    }
    if (quote) continue;
    if (s[i] === "(") depth++;
    if (s[i] === ")") {
      if (depth > 0) depth--;
    }
    if (!depth && s[i] === ",") {
      fields.push(s.slice(start, i).trim());
      start = i + 1;
    }
  }
  const tail = s.slice(start).trim();
  return [...fields, tail];
}
import { aperture, type StepRow } from "./aperture";
export function readLabels(source: string) {
  const hasFills = /IFCRELFILLSELEMENT/i.test(source);
  const geometry = new Map<string, StepRow>();
  const levels = new Map<string, Floor>(),
    parent = new Map<string, string>();
  const fills = new Map<string, string>();
  const products = new Map<string, Semantic>(),
    refs = new Map<string, string[]>();
  let scale = 1;
  const tokens = /#\d+\s*=\s*IFC\w+\s*\(|'(?:[^']|'')*'|\/\*[\s\S]*?\*\/|;/gi;
  let start = 0,
    id = "",
    type = "";
  for (const token of source.matchAll(tokens)) {
    const value = token[0];
    if (value.startsWith("#")) {
      [id, type] = value.toUpperCase().split(/\s*=\s*/);
      type = type.slice(0, -1).trim();
      start = token.index! + value.length;
    }
    if (value !== ";" || !id) continue;
    const key = id;
    id = "";
    const geometric =
      hasFills &&
      /^IFC(OPENINGELEMENT|CARTESIANPOINT|DIRECTION|LOCALPLACEMENT|AXIS2PLACEMENT3D|PRODUCTDEFINITIONSHAPE|SHAPEREPRESENTATION|FACETEDBREP|CLOSEDSHELL|FACE|FACEOUTERBOUND|POLYLOOP)$/.test(
        type,
      );
    if (
      geometric ||
      type === "IFCCARTESIANPOINT" ||
      type === "IFCLOCALPLACEMENT" ||
      type === "IFCAXIS2PLACEMENT3D" ||
      type === "IFCSIUNIT" ||
      type === "IFCRELCONTAINEDINSPATIALSTRUCTURE" ||
      type === "IFCRELAGGREGATES" ||
      type === "IFCRELVOIDSELEMENT" ||
      source.slice(start, token.index).trimStart().startsWith("'")
    ) {
      const a = split(source.slice(start, token.index).trimEnd().slice(0, -1));
      if (geometric) geometry.set(key, { type, args: a });
      if (type === "IFCSIUNIT" && a[1] === ".LENGTHUNIT.")
        scale = a[2] === ".MILLI." ? 0.001 : a[2] === ".CENTI." ? 0.01 : 1;
      if (
        type === "IFCRELCONTAINEDINSPATIALSTRUCTURE" ||
        type === "IFCRELAGGREGATES"
      ) {
        const aggregate = type === "IFCRELAGGREGATES";
        for (const child of a[aggregate ? 5 : 4]?.match(/#\d+/g) ?? [])
          parent.set(child, a[aggregate ? 4 : 5]);
      } else if (type === "IFCRELVOIDSELEMENT") parent.set(a[5], a[4]);
      else if (type === "IFCRELFILLSELEMENT") fills.set(a[5], a[4]);
      else if (
        type === "IFCBUILDINGSTOREY" ||
        type === "IFCCARTESIANPOINT" ||
        type === "IFCLOCALPLACEMENT" ||
        type === "IFCAXIS2PLACEMENT3D"
      )
        refs.set(key, a);
      else if (
        a.length >= 7 &&
        label(a[0]).length === 22 &&
        !type.startsWith("IFCREL")
      ) {
        products.set(key, {
          guid: label(a[0]),
          type,
          tag: label(a[7]),
          subtype: a[8]?.startsWith(".") ? a[8].replace(/\./g, "") : "",
        });
      }
      if (type === "IFCBUILDINGSTOREY")
        levels.set(key, { key: label(a[0]) || key, name: label(a[2]) || key });
    }
  }
  for (const [key, floor] of levels) {
    const a = refs.get(key);
    if (!a) continue;
    const placement = refs.get(a[5]),
      axis = placement && refs.get(placement[1]),
      point = axis && refs.get(axis[0]);
    const z = Number(
      a[9] === "$" ? point?.[0].slice(1, -1).split(",")[2] : a[9],
    );
    if (Number.isFinite(z)) floor.elevation = z * scale;
  }
  const result = new Map<string, Semantic>();
  for (const [key, item] of products) {
    const opening = fills.get(key);
    if (opening) {
      const size = aperture(geometry, opening, scale);
      if (size) item.aperture = size;
      item.opening = products.get(opening)?.guid;
      item.host = products.get(parent.get(opening) ?? "")?.guid;
    }
    let ref = parent.get(key);
    if (ref && products.has(ref)) item.parentType = products.get(ref)?.type;
    const path = new Set<string>();
    while (ref && !levels.has(ref) && !path.has(ref)) {
      path.add(ref);
      ref = parent.get(ref);
    }
    if (ref && levels.has(ref)) {
      item.floor = levels.get(ref);
      // Keep immediate parents for subsequent fill and assembly lookups.
    }
    result.set(item.guid, item);
  }
  return result;
}
