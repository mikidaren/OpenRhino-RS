export const formats = {
  A1: [841, 594],
  A2: [594, 420],
  A3: [420, 297],
  A4: [297, 210],
} as const;
export const scales = [50, 100, 200, 500];
export type Block = {
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  content?: "section" | "summary" | "structure" | "openings" | "image" | "dimension";
  dimensionId?:string;
  plane?: { axis: "x" | "y" | "z"; position: number; flip: boolean };
  scale?: number;
  image?: string;
  offset?: number;
};
export type Page = {
  paper: keyof typeof formats;
  portrait: boolean;
  name: string;
  no: string;
  designer: string;
  revision: string;
  date: string;
  scale: number;
  blocks: Block[];
};
export type Book = { project: string; pages: Page[] };
export function page(n: number, zh: boolean, date: string): Page {
  return {
    paper: "A3",
    portrait: false,
    name: zh ? "建筑图" : "Drawing",
    no: "A-" + String(n).padStart(2, "0"),
    designer: "",
    revision: "01",
    date,
    scale: 100,
    blocks: [],
  };
}
const finite = (v: unknown, fallback = 0): number =>
  typeof v === "number" && Number.isFinite(v) ? v : fallback;
export function size(p: Page) {
  const dims = (formats as Record<string, readonly number[]>)[p?.paper as string];
  if (!Array.isArray(dims) || dims.length < 2) return [0, 0];
  const w = finite(dims[0], 0),
    h = finite(dims[1], 0);
  return p?.portrait ? [h, w] : [w, h];
}
export function fit(p: Page, b: Block) {
  const [width, height] = size(p);
  const bw = finite(b?.w, 12),
    bh = finite(b?.h, 10),
    bx = finite(b?.x, 10),
    by = finite(b?.y, 10);
  const w = Math.max(12, Math.min(finite(width, 0) - 20, bw)),
    h = Math.max(10, Math.min(finite(height, 0) - 52, bh));
  const safeW = Number.isFinite(w) ? w : 12,
    safeH = Number.isFinite(h) ? h : 10;
  return {
    ...b,
    w: safeW,
    h: safeH,
    x: Math.max(10, Math.min(finite(width, 0) - 10 - safeW, bx)),
    y: Math.max(10, Math.min(finite(height, 0) - 42 - safeH, by)),
  };
}
function snap(value: number, edges: number[]) {
  const v = finite(value, 0);
  const safeEdges = (Array.isArray(edges) ? edges : []).filter((x) =>
    Number.isFinite(x),
  );
  const base = Math.round(v / 5) * 5;
  if (!safeEdges.length) return base;
  return safeEdges.reduce(
    (best, x) => (Math.abs(v - x) < Math.abs(v - best) ? x : best),
    base,
  );
}
export function drag(
  p: Page,
  i: number,
  b: Block,
  dx: number,
  dy: number,
  resize: boolean,
) {
  const [w, h] = size(p);
  const blocks = Array.isArray(p?.blocks) ? p.blocks : [];
  const others = blocks.filter((_, j) => j !== i);
  const xs = [10, w - 10, w / 2, ...others.flatMap((a) => [a?.x, (a?.x ?? 0) + (a?.w ?? 0)])],
    ys = [10, h - 42, ...others.flatMap((a) => [a?.y, (a?.y ?? 0) + (a?.h ?? 0)])];
  const ddx = finite(dx, 0),
    ddy = finite(dy, 0);
  return fit(
    p,
    resize
      ? {
          ...b,
          w: snap(finite(b?.x, 0) + finite(b?.w, 0) + ddx, xs) - finite(b?.x, 0),
          h: snap(finite(b?.y, 0) + finite(b?.h, 0) + ddy, ys) - finite(b?.y, 0),
        }
      : {
          ...b,
          x: snap(finite(b?.x, 0) + ddx, xs.concat(xs.map((x) => x - finite(b?.w, 0)))),
          y: snap(finite(b?.y, 0) + ddy, ys.concat(ys.map((y) => y - finite(b?.h, 0)))),
        },
  );
}
const record = (v: unknown): v is Record<string, unknown> =>
  !!v && typeof v === "object" && !Array.isArray(v);
function validBlock(b: unknown) {
  return (
    record(b) &&
    typeof b.text === "string" &&
    (b.content === undefined ||
      (["section", "summary", "structure", "openings", "image","dimension"].includes(
        String(b.content),
      ) &&
        typeof b.content === "string")) &&
    (b.dimensionId===undefined||typeof b.dimensionId==="string") &&
    (b.content!=="dimension"||typeof b.dimensionId==="string"&&b.dimensionId.length>0) &&
    (b.image === undefined ||
      (typeof b.image === "string" &&
        /^data:image\/(jpeg|png);base64,[a-zA-Z0-9+/]+=*$/.test(b.image))) &&
    (b.scale === undefined ||
      (typeof b.scale === "number" && scales.includes(b.scale))) &&
    (b.offset === undefined ||
      (Number.isSafeInteger(b.offset) && Number(b.offset) >= 0)) &&
    (b.plane === undefined ||
      (record(b.plane) &&
        typeof b.plane.axis === "string" &&
        ["x", "y", "z"].includes(b.plane.axis) &&
        Number.isFinite(b.plane.position) &&
        typeof b.plane.flip === "boolean")) &&
    ["x", "y", "w", "h"].every((k) => Number.isFinite(b[k])) &&
    Number(b.w) > 0 &&
    Number(b.h) > 0
  );
}
export function validBook(v: unknown): v is Book {
  return (
    record(v) &&
    typeof v.project === "string" &&
    Array.isArray(v.pages) &&
    v.pages.length > 0 &&
    v.pages.every(
      (p: unknown) =>
        record(p) &&
        typeof p.paper === "string" &&
        Object.keys(formats).includes(p.paper) &&
        typeof p.portrait === "boolean" &&
        ["name", "no", "designer", "revision", "date"].every(
          (k) => typeof p[k] === "string",
        ) &&
        typeof p.scale === "number" &&
        scales.includes(p.scale) &&
        Array.isArray(p.blocks) &&
        p.blocks.every(validBlock),
    )
  );
}
