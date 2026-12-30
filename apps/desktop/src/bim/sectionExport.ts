import { categories } from "./index";
import type { Panel } from "./sectionCap";
type P = number[];
const cross = (a: P, b: P, c: P) =>
  (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
const mm = (n: number) => +(n * 1000).toFixed(3);
const xml = (s: string) =>
  s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
// Clip each edge in barycentric coordinates against nearer triangles.
// Only projected edges need this pass, never the interactive cut.
function visibility(parts: Panel[]) {
  const tiles = new Map<string, Set<P[]>>(),
    large = new Set<P[]>();
  function scan(pts: P[], visit: (key: string) => void) {
    if (
      !Array.isArray(pts) ||
      pts.length < 2 ||
      pts.some(
        (p) =>
          !Array.isArray(p) ||
          p.length < 2 ||
          !Number.isFinite(p[0]) ||
          !Number.isFinite(p[1]),
      )
    )
      return false;
    const x = pts.map((p) => Math.floor(p[0] / 2)),
      y = pts.map((p) => Math.floor(p[1] / 2));
    const x0 = Math.min(...x),
      x1 = Math.max(...x),
      y0 = Math.min(...y),
      y1 = Math.max(...y);
    if (
      (x1 - x0 + 1) * (y1 - y0 + 1) > 1024 ||
      ![x0, x1, y0, y1].every(Number.isSafeInteger)
    )
      return false;
    for (let i = x0; i <= x1; i++)
      for (let j = y0; j <= y1; j++) visit(i + "," + j);
    return true;
  }
  const all = parts
    .flatMap((p) => [
      ...p.triangles,
      ...p.faces.map((f) => f.map((v) => [v.x, v.y, 0])),
    ])
    .filter(([a, b, c]) => Math.abs(cross(a, b, c)) > 1e-12);
  for (const t of all)
    if (
      !scan(t, (k) => {
        if (!tiles.has(k)) tiles.set(k, new Set());
        tiles.get(k)!.add(t);
      })
    )
      large.add(t);
  return ([a, b]: P[]) => {
    if (Math.hypot(a[0] - b[0], a[1] - b[1]) < 1e-7) return [];
    const near = new Set(large);
    const indexed = scan([a, b], (k) =>
      tiles.get(k)?.forEach((t) => near.add(t)),
    );
    let ranges = [[0, 1]];
    for (const [u, v, w] of indexed ? near : all) {
      const area = cross(u, v, w);
      function tests(p: P) {
        const i = cross(v, w, p) / area,
          j = cross(w, u, p) / area,
          k = 1 - i - j;
        return [i, j, k, i * u[2] + j * v[2] + k * w[2] - p[2] - 1e-7];
      }
      const start = tests(a),
        end = tests(b);
      let lo = 0,
        hi = 1;
      for (let i = 0; i < 4; i++) {
        const x = start[i],
          y = end[i];
        if (x < 0 && y < 0) {
          hi = -1;
          break;
        }
        if (x < 0) lo = Math.max(lo, x / (x - y));
        if (y < 0) hi = Math.min(hi, x / (x - y));
      }
      if (lo >= hi) continue;
      ranges = ranges.flatMap(([l, h]) =>
        [
          [l, Math.min(h, lo)],
          [Math.max(l, hi), h],
        ].filter(([s, e]) => s + 1e-8 < e),
      );
      if (!ranges.length) break;
    }
    return ranges.map((r) => r.map((t) => a.map((x, i) => x + (b[i] - x) * t)));
  };
}
export function drawing(
  parts: Panel[],
  title: string,
  format: "svg" | "dxf",
  light: boolean,
) {
  const visible = visibility(parts),
    seen = new Set<string>();
  const layers = categories.map((c) => c.toUpperCase());
  let x = Infinity,
    y = Infinity,
    X = -Infinity,
    Y = -Infinity;
  const lines: string[] = [];
  const path = (pts: P[], closed: boolean, layer: string) => {
    if (!Array.isArray(pts) || pts.length < (closed ? 3 : 2)) return "";
    const coords = pts.map((p) => [mm(p[0]), mm(p[1])]);
    if (coords.some(([a, b]) => !Number.isFinite(a) || !Number.isFinite(b)))
      return "";
    const id =
      layer +
      coords
        .map((p) => p.join(","))
        .sort()
        .join(";");
    if (!closed && seen.has(id)) return "";
    seen.add(id);
    for (const [a, b] of coords) {
      x = Math.min(x, a);
      X = Math.max(X, a);
      y = Math.min(y, -b);
      Y = Math.max(Y, -b);
    }
    lines.push(
      "0",
      "LWPOLYLINE",
      "100",
      "AcDbEntity",
      "8",
      layer,
      "370",
      closed ? "50" : "13",
      "100",
      "AcDbPolyline",
      "90",
      String(coords.length),
      "70",
      closed ? "1" : "0",
      ...coords.flatMap(([a, b]) => ["10", String(a), "20", String(b)]),
    );
    return (
      "M" + coords.map(([a, b]) => a + " " + -b).join("L") + (closed ? "Z" : "")
    );
  };
  const groups = layers.map((layer) => {
    let body = "";
    for (const p of parts.filter(
      (part) => part.category.toUpperCase() === layer,
    )) {
      const thin = p.edges
        .flatMap(visible)
        .map((e) => path(e, false, layer))
        .join("");
      const bold = p.rings
        .map((r) =>
          path(
            r.map((v) => [v.x, v.y]),
            true,
            layer,
          ),
        )
        .join("");
      if (thin) body += '<path fill="none" stroke-width="2" d="' + thin + '"/>';
      if (bold)
        body +=
          '<path fill="' +
          (light ? "#d3d0c2" : "#27292b") +
          '" fill-rule="evenodd" stroke-width="12" d="' +
          bold +
          '"/>';
      for (const [a, b, c] of p.faces) {
        for (const v of [a, b, c]) {
          const vx = mm(v.x),
            vy = mm(v.y);
          if (Number.isFinite(vx)) {
            x = Math.min(x, vx);
            X = Math.max(X, vx);
          }
          if (Number.isFinite(vy)) {
            y = Math.min(y, -vy);
            Y = Math.max(Y, -vy);
          }
        }
        lines.push(
          "0",
          "SOLID",
          "100",
          "AcDbEntity",
          "8",
          layer,
          "62",
          light ? "253" : "250",
          "100",
          "AcDbTrace",
          ...[a, b, c, c].flatMap((v, i) => [
            String(10 + i),
            String(mm(v.x)),
            String(20 + i),
            String(mm(v.y)),
            String(30 + i),
            "0",
          ]),
        );
      }
    }
    return '<g id="' + xml(layer) + '">' + body + "</g>";
  });
  if (![x, y, X, Y].every(Number.isFinite)) return "";
  const heading = title.replace(/[\r\n]/g, " ");
  if (format === "dxf")
    return [
      "0",
      "SECTION",
      "2",
      "HEADER",
      "9",
      "$ACADVER",
      "1",
      "AC1021",
      "9",
      "$INSUNITS",
      "70",
      "4",
      "0",
      "ENDSEC",
      "0",
      "SECTION",
      "2",
      "TABLES",
      "0",
      "TABLE",
      "2",
      "LAYER",
      "70",
      String(layers.length + 1),
      ...["0", ...layers].flatMap((l) => [
        "0",
        "LAYER",
        "100",
        "AcDbSymbolTableRecord",
        "100",
        "AcDbLayerTableRecord",
        "2",
        l,
        "70",
        "0",
        "62",
        "7",
        "6",
        "CONTINUOUS",
      ]),
      "0",
      "ENDTAB",
      "0",
      "ENDSEC",
      "0",
      "SECTION",
      "2",
      "ENTITIES",
      "0",
      "TEXT",
      "100",
      "AcDbEntity",
      "8",
      "0",
      "100",
      "AcDbText",
      "10",
      x,
      "20",
      -y + 140,
      "40",
      100,
      "1",
      heading,
      "100",
      "AcDbText",
      ...lines,
      "0",
      "ENDSEC",
      "0",
      "EOF",
      "",
    ].join("\r\n");
  const width = Math.max(X - x + 200, heading.length * 104 + 200),
    height = Y - y + 450;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}mm" height="${height}mm" viewBox="${x - 100} ${y - 350} ${width} ${height}"><text x="${x}" y="${y - 140}" font-size="100">${xml(heading)}</text><g stroke="#191919" stroke-linejoin="round">${groups.join("")}</g></svg>`;
}
