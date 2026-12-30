import { Pdf } from "./archive";
import { lines, num, outline } from "./vector";
const points = 72 / 25.4;
function rgb(color: string) {
  const values = color.match(/\d+/g);
  if (!values || values.length < 3) throw Error(color);
  return values
    .slice(0, 3)
    .map((c) => num(Number(c) / 255))
    .join(" ");
}
function ring(r: number) {
  const k = num(r * 0.55228475);
  return (
    r +
    " 0 m" +
    "\n" +
    [
      `${r} ${k} ${k} ${r} 0 ${r}`,
      `-${k} ${r} -${r} ${k} -${r} 0`,
      `-${r} -${k} -${k} -${r} 0 -${r}`,
      `${k} -${r} ${r} -${k} ${r} 0`,
    ].join(" c\n") +
    " c h"
  );
}
const numbers = (...v: number[]) => v.map(num).join(" ");
const read = (e: Element, k: string) => Number(e.getAttribute(k) ?? 0);
const utf16 = (s: string) =>
  s
    .split("")
    .map((c) => c.charCodeAt(0).toString(16).padStart(4, "0"))
    .join("");
export async function pdf(roots: SVGSVGElement[]) {
  const list = Array.isArray(roots) ? roots : [];
  const file = new Pdf(),
    pages: number[] = [];
  const cache = new Map<string, { id: number; advance: number }>();
  const canvas = document.createElement("canvas");
  canvas.width = 180;
  canvas.height = 160;
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  for (const root of list) {
    const { width, height } = root.viewBox?.baseVal ?? { width: 0, height: 0 };
    if (
      !Number.isFinite(width) ||
      !Number.isFinite(height) ||
      width <= 0 ||
      height <= 0
    )
      throw Error("page size");
    const ops = [
      numbers(points, 0, 0, -points, 0, height * points) + " cm",
      "1 j",
    ];
    const refs = new Set<number>();
    function text(e: SVGTextElement, style: CSSStyleDeclaration) {
      const value = e.textContent ?? "";
      if (!value.trim()) return;
      const em = 112;
      ctx.font =
        style.fontWeight + " " + em + "px Arial, Microsoft YaHei, sans-serif";
      const chars = Array.from(value, (c) => {
        const key = ctx.font + "/" + c;
        const known = cache.get(key);
        if (known) return known;
        ctx.clearRect(0, 0, 180, 160);
        ctx.fillText(c, 16, 124);
        const d = outline(ctx.getImageData(0, 0, 180, 160).data, 180, 160);
        const glyph = {
          id: file.stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 180 160] /Resources << >>",
            d,
          ),
          advance: ctx.measureText(c).width,
        };
        cache.set(key, glyph);
        return glyph;
      });
      const total = chars.reduce((v, g) => v + g.advance, 0);
      if (!total) return;
      const w = read(e, "textLength") || e.getComputedTextLength();
      const fontSize = parseFloat(style.fontSize);
      if (!Number.isFinite(w) || !Number.isFinite(fontSize) || fontSize <= 0)
        return;
      const sx = w / total,
        sy = fontSize / em;
      let x =
        read(e, "x") -
        (style.textAnchor === "end"
          ? w
          : style.textAnchor === "middle"
            ? w / 2
            : 0);
      ops.push(
        "/Span << /ActualText <FEFF" + utf16(value) + "> >> BDC",
        rgb(style.fill) + " rg",
      );
      for (const { id, advance } of chars) {
        refs.add(id);
        ops.push(
          "q " +
            numbers(sx, 0, 0, sy, x - 16 * sx, read(e, "y") - 124 * sy) +
            " cm /I" +
            id +
            " Do Q",
        );
        x += advance * sx;
      }
      ops.push("EMC");
    }
    async function visit(e: SVGGraphicsElement) {
      const w = read(e, "width"),
        h = read(e, "height"),
        s = getComputedStyle(e);
      ops.push("q");
      for (const transform of Array.from(e.transform.baseVal)) {
        const m = transform.matrix;
        ops.push(numbers(m.a, m.b, m.c, m.d, m.e, m.f) + " cm");
      }
      switch (e.localName) {
        case "g":
        case "svg":
          if (e.localName === "svg" && e !== root)
            ops.push("0 0 " + numbers(w, h) + " re W n");
          for (const child of Array.from(e.children))
            await visit(child as SVGGraphicsElement);
          break;
        case "image": {
          const src = e.getAttribute("href");
          if (typeof src !== "string" || !src) throw Error("image");
          const img = new Image();
          img.src = src;
          await img.decode();
          if (!img.width || !img.height) throw Error("image");
          const scale = Math.min(w / img.width, h / img.height);
          const iw = img.width * scale,
            ih = img.height * scale;
          let data = src;
          if (!src.startsWith("data:image/jpeg;")) {
            const surface = document.createElement("canvas");
            surface.width = img.width;
            surface.height = img.height;
            surface.getContext("2d")!.drawImage(img, 0, 0);
            data = surface.toDataURL("image/jpeg", 0.95);
          }
          const encoded = data.split(",")[1];
          if (typeof encoded !== "string") throw Error("image");
          const bytes = Uint8Array.from(atob(encoded), (c) =>
            c.charCodeAt(0),
          );
          const id = file.stream(
            `/Type /XObject /Subtype /Image /ColorSpace /DeviceRGB /BitsPerComponent 8 /Width ${img.width} /Height ${img.height} /Filter /DCTDecode`,
            bytes,
          );
          refs.add(id);
          ops.push(
            numbers(iw, 0, 0, -ih, (w - iw) / 2, (h + ih) / 2) +
              " cm /I" +
              id +
              " Do",
          );
          break;
        }
        case "text":
          text(e as SVGTextElement, s);
          break;
        case "path":
        case "rect":
        case "circle": {
          const fill = s.fill !== "none",
            stroke = s.stroke !== "none";
          if (fill) ops.push(rgb(s.fill) + " rg");
          if (stroke)
            ops.push(
              rgb(s.stroke) + " RG",
              num(parseFloat(s.strokeWidth)) + " w",
            );
          ops.push(
            e.localName === "rect"
              ? numbers(read(e, "x"), read(e, "y"), w, h) + " re"
              : e.localName === "circle"
                ? ring(read(e, "r"))
                : lines(e.getAttribute("d") ?? ""),
          );
          ops.push(
            fill
              ? (stroke ? "B" : "f") + (s.fillRule === "evenodd" ? "*" : "")
              : stroke
                ? "S"
                : "n",
          );
          break;
        }
        default:
          throw Error(e.localName);
      }
      ops.push("Q");
    }
    await visit(root);
    const stream = file.stream("", ops.join("\n"));
    const resources = Array.from(
      refs,
      (id) => "/I" + id + " " + id + " 0 R",
    ).join(" ");
    pages.push(
      file.add(
        `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${numbers(width * points, height * points)}] /Resources << /XObject << ${resources} >> >> /Contents ${stream} 0 R >>`,
      ),
    );
  }
  return file.finish(pages);
}
