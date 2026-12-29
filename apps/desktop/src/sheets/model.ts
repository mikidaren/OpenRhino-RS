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
  content?: "section" | "summary" | "structure" | "openings" | "image";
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
export function size(p: Page) {
  const [w, h] = formats[p.paper];
  return p.portrait ? [h, w] : [w, h];
}
export function fit(p: Page, b: Block) {
  const [width, height] = size(p);
  const w = Math.max(12, Math.min(width - 20, b.w)),
    h = Math.max(10, Math.min(height - 52, b.h));
  return {
    ...b,
    w,
    h,
    x: Math.max(10, Math.min(width - 10 - w, b.x)),
    y: Math.max(10, Math.min(height - 42 - h, b.y)),
  };
}
function snap(value: number, edges: number[]) {
  return edges.reduce(
    (best, x) => (Math.abs(value - x) < Math.abs(value - best) ? x : best),
    Math.round(value / 5) * 5,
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
  const [w, h] = size(p),
    others = p.blocks.filter((_, j) => i !== j);
  const xs = [10, w - 10, w / 2, ...others.flatMap((a) => [a.x, a.x + a.w])],
    ys = [10, h - 42, ...others.flatMap((a) => [a.y, a.y + a.h])];
  return fit(
    p,
    resize
      ? {
          ...b,
          w: snap(b.x + b.w + dx, xs) - b.x,
          h: snap(b.y + b.h + dy, ys) - b.y,
        }
      : {
          ...b,
          x: snap(b.x + dx, xs.concat(xs.map((x) => x - b.w))),
          y: snap(b.y + dy, ys.concat(ys.map((y) => y - b.h))),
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
      (["section", "summary", "structure", "openings", "image"].includes(
        String(b.content),
      ) &&
        typeof b.content === "string")) &&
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
