// Only the straight-line subset emitted by Paper and the BIM section exporter.
export function lines(path: string) {
  const tokens =
    path.match(/[a-zA-Z]|[-+]?(?:\d*\.)?\d+(?:e[-+]?\d+)?/gi) ?? [];
  let x = 0,
    y = 0,
    i = 0;
  const out: string[] = [];
  const next = () => {
    const v = Number(tokens[i++]);
    if (!Number.isFinite(v)) throw Error("path");
    return v;
  };
  while (i < tokens.length) {
    const cmd = tokens[i++];
    switch (cmd) {
      case "Z":
      case "z":
        out.push("h");
        continue;
      case "M":
      case "L":
        x = next();
        y = next();
        break;
      case "m":
      case "l":
        x += next();
        y += next();
        break;
      case "H":
        x = next();
        break;
      case "V":
        y = next();
        break;
      case "h":
        x += next();
        break;
      case "v":
        y += next();
        break;
      default:
        throw Error("path " + cmd);
    }
    out.push(num(x) + " " + num(y) + (cmd.toLowerCase() === "m" ? " m" : " l"));
  }
  return out.join("\n");
}
export function num(n: number) {
  if (!Number.isFinite(n)) throw Error("coordinate");
  return n.toFixed(7).replace(/\.?0+$/, "");
}
// Extract reusable glyph outlines from the local browser font. Each oriented
// edge borders ink on exactly one side. Even-odd fill retains counters.
export function outline(a: Uint8ClampedArray, w: number, h: number) {
  const edges = new Map<number, number[]>(),
    stride = w + 1;
  function edge(u: number, v: number) {
    const row = edges.get(u);
    if (row) row.push(v);
    else edges.set(u, [v]);
  }
  const ink = (i: number) => a[i * 4 + 3] >= 128;
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const i = y * w + x,
        p = y * stride + x;
      if (!ink(i)) continue;
      if (!y || !ink(i - w)) edge(p, p + 1);
      if (x === w - 1 || !ink(i + 1)) edge(p + 1, p + stride + 1);
      if (y === h - 1 || !ink(i + w)) edge(p + stride + 1, p + stride);
      if (!x || !ink(i - 1)) edge(p + stride, p);
    }
  const xy = (p: number) => (p % stride) + " " + Math.floor(p / stride);
  let result = "";
  for (const [start, ends] of edges)
    while (ends.length) {
      let p = start,
        dir = 0;
      result += xy(p) + " m ";
      do {
        const q = edges.get(p)!.pop()!;
        if (dir && q - p !== dir) result += xy(p) + " l ";
        dir = q - p;
        p = q;
      } while (p !== start);
      result += "h\n";
    }
  return result + "f*";
}
