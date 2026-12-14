import type { Pt } from "../core/geometry/math";
import { flatRingSurface } from "../core/geometry/siteGrading";

type Token = { code: number; value: string };

// Autodesk HATCH / Boundary Path Data. Consume an ordered, bounded subset;
// 72/73/93 and coordinate groups have different meanings in each path type.
// A missing or unsupported edge invalidates the entire hatch, never one loop.
export function readSolidHatch(tokens: Token[]) {
  const marker = tokens.findIndex(t => t.code === 100 && t.value === "AcDbHatch");
  if (marker < 0 || tokens.slice(0, marker).some(t =>
    ![5, 330, 100, 67, 410, 8, 6, 62, 420, 370].includes(t.code))) return null;
  let i = marker + 1;
  function requireTag(ok: boolean) {
    if (!ok) throw Error("Unsupported HATCH record");
  }
  function take(code: number) {
    const t = tokens[i++];
    requireTag(t?.code === code);
    return t.value;
  }
  function number(code: number) {
    const s = take(code);
    requireTag(/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(s) && Number.isFinite(Number(s)));
    return Number(s);
  }
  function expect(code: number, value: number) {
    requireTag(number(code) === value);
  }
  try {
    expect(10,0); expect(20,0);
    const z = number(30);
    if (tokens[i]?.code === 210) {
      expect(210,0); expect(220,0); expect(230,1);
    }
    requireTag(take(2) === "SOLID");
    expect(70,1); expect(71,0);
    const count = number(91);
    requireTag(count === 1 || count === 2 || count === 3);
    const rings: Pt[][] = [];
    let remaining = 512; // Keep the original two-loop work bound.
    for (let r = 0; r < count; r++) {
      const flags = number(92);
      const poly = flags === (r === 0 ? 3 : 2);
      requireTag(poly || flags === (r === 0 ? 1 : 0));
      if (poly) { expect(72,0); expect(73,1); }
      const n = number(93);
      requireTag(Number.isInteger(n) && n >= 3 && n <= 256 && n <= remaining);
      remaining -= n;
      const ring: Pt[] = [];
      let end: Pt | undefined;
      for (let j = 0; j < n; j++) {
        if (!poly) expect(72,1);
        const start: Pt = [number(10), number(20), z];
        if (end) requireTag(start[0] === end[0] && start[1] === end[1]);
        ring.push(start);
        if (!poly) end = [number(11), number(21), z];
      }
      if (end) requireTag(end[0] === ring[0][0] && end[1] === ring[0][1]);
      expect(97,0);
      rings.push(ring);
    }
    expect(75,0); expect(76,1);
    if (tokens[i]?.code === 98) {
      const seeds = number(98);
      requireTag(seeds === 0 || seeds === 1);
      if (seeds) { number(10); number(20); }
    }
    requireTag(i === tokens.length);
    return flatRingSurface(rings[0], ...rings.slice(1));
  } catch {
    return null;
  }
}
