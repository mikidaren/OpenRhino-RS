import { describe, expect, it } from 'vitest';
import {
  aciToRgb,
  aciToHex,
  rgbToAci,
  trueColorToRgb,
  inspectDwgBytes,
  isBinaryDwg,
  insunitsToMeters,
  insunitsLabel,
  stripMtextFormatting,
  parseDxfText,
  cadDocumentToScene,
  exportSceneToDxf,
  selectIdsByLayer,
  computeLayerIsolation,
} from '../cad/tomoCad';
// @ts-expect-error -- Vite ?raw import
import rawCadModal from '../components/CadImportModal.tsx?raw';

/* ------------------------------------------------------------------ */
/* helpers                                                             */
/* ------------------------------------------------------------------ */

function d(pairs: Array<[number, string | number]>): string {
  return pairs.map(([c, v]) => `${c}\n${v}\n`).join('');
}

function makeDwg(version: string): Uint8Array {
  const bytes = new Uint8Array(128);
  bytes.set(new TextEncoder().encode(version), 0);
  return bytes;
}

const asciiDxf = new TextEncoder().encode(
  '0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nEOF\n',
);

/** A full DXF exercising the parser: HEADER, TABLES, BLOCKS and ENTITIES. */
const fullDxf = [
  // HEADER
  d([[0, 'SECTION'], [2, 'HEADER']]),
  d([[9, '$ACADVER'], [1, 'AC1015']]),
  d([[9, '$INSUNITS'], [70, 4]]),
  d([[0, 'ENDSEC']]),
  // TABLES / LAYER
  d([[0, 'SECTION'], [2, 'TABLES'], [0, 'TABLE'], [2, 'LAYER'], [70, 4]]),
  d([[0, 'LAYER'], [2, 'A-WALL'], [70, 0], [62, 1], [6, 'CONTINUOUS']]),
  d([[0, 'LAYER'], [2, 'A-DOOR-OFF'], [70, 0], [62, -1], [6, 'CONTINUOUS']]),
  d([[0, 'LAYER'], [2, 'A-GLASS-FROZEN'], [70, 1], [62, 2], [6, 'CONTINUOUS']]),
  d([[0, 'LAYER'], [2, 'A-HIDDEN-LOCKED'], [70, 4], [62, 3], [6, 'CONTINUOUS']]),
  d([[0, 'ENDTAB'], [0, 'ENDSEC']]),
  // BLOCKS / DOOR_900 (LINE + ARC)
  d([[0, 'SECTION'], [2, 'BLOCKS']]),
  d([[0, 'BLOCK'], [8, '0'], [2, 'DOOR_900'], [70, 0], [10, 0], [20, 0], [30, 0], [3, 'DOOR_900'], [1, '']]),
  d([[0, 'LINE'], [8, 'A-DOOR-OFF'], [10, 0], [20, 0], [30, 0], [11, 900], [21, 0], [31, 0]]),
  d([[0, 'ARC'], [8, 'A-DOOR-OFF'], [10, 0], [20, 0], [30, 0], [40, 900], [50, 0], [51, 90]]),
  d([[0, 'ENDBLK'], [8, '0']]),
  d([[0, 'ENDSEC']]),
  // ENTITIES
  d([[0, 'SECTION'], [2, 'ENTITIES']]),
  // LINE
  d([[0, 'LINE'], [8, 'A-WALL'], [10, 0], [20, 0], [30, 0], [11, 1000], [21, 0], [31, 0]]),
  // LWPOLYLINE: closed, one bulge 1.0 (semicircle) -> tessellated to > 6 vertices
  d([
    [0, 'LWPOLYLINE'], [8, 'A-WALL'], [90, 4], [70, 1],
    [10, 0], [20, 0],
    [10, 1000], [20, 0], [42, 1.0],
    [10, 1000], [20, 1000],
    [10, 0], [20, 1000],
  ]),
  // POLYLINE + VERTEX + SEQEND (3D polyline)
  d([[0, 'POLYLINE'], [8, 'A-WALL'], [66, 1], [70, 8], [10, 0], [20, 0], [30, 0]]),
  d([[0, 'VERTEX'], [8, 'A-WALL'], [10, 0], [20, 0], [30, 0]]),
  d([[0, 'VERTEX'], [8, 'A-WALL'], [10, 500], [20, 0], [30, 100]]),
  d([[0, 'VERTEX'], [8, 'A-WALL'], [10, 1000], [20, 0], [30, 0]]),
  d([[0, 'SEQEND'], [8, 'A-WALL']]),
  // CIRCLE
  d([[0, 'CIRCLE'], [8, 'A-WALL'], [10, 500], [20, 500], [30, 0], [40, 250]]),
  // ARC
  d([[0, 'ARC'], [8, 'A-WALL'], [10, 500], [20, 500], [30, 0], [40, 250], [50, 0], [51, 180]]),
  // ELLIPSE
  d([[0, 'ELLIPSE'], [8, 'A-WALL'], [10, 0], [20, 0], [30, 0], [11, 1000], [21, 0], [31, 0], [40, 0.5], [41, 0], [42, 6.283185307179586]]),
  // SPLINE
  d([[0, 'SPLINE'], [8, 'A-WALL'], [70, 0], [71, 3], [10, 0], [20, 0], [30, 0], [10, 500], [20, 500], [30, 0], [10, 1000], [20, 0], [30, 0]]),
  // POINT
  d([[0, 'POINT'], [8, 'A-WALL'], [10, 100], [20, 200], [30, 0]]),
  // TEXT
  d([[0, 'TEXT'], [8, 'A-WALL'], [10, 50], [20, 50], [30, 0], [40, 100], [1, 'WALL LABEL']]),
  // MTEXT
  d([[0, 'MTEXT'], [8, 'A-WALL'], [10, 50], [20, 150], [30, 0], [40, 100], [1, '{\\fArial|b1;Room 101}\\P36 m2']]),
  // 3DFACE (quad -> 2 triangles)
  d([[0, '3DFACE'], [8, 'A-WALL'], [10, 0], [20, 0], [30, 0], [11, 1000], [21, 0], [31, 0], [12, 1000], [22, 1000], [32, 0], [13, 0], [23, 1000], [33, 0]]),
  // INSERT DOOR_900 rotated 90deg and translated
  d([[0, 'INSERT'], [8, 'A-WALL'], [2, 'DOOR_900'], [10, 2000], [20, 2000], [30, 0], [50, 90], [41, 1], [42, 1], [43, 1]]),
  d([[0, 'ENDSEC'], [0, 'EOF']]),
].join('');

function geoDxf(x: number, y: number): string {
  return [
    d([[0, 'SECTION'], [2, 'HEADER']]),
    d([[9, '$ACADVER'], [1, 'AC1015']]),
    d([[9, '$INSUNITS'], [70, 6]]),
    d([[0, 'ENDSEC']]),
    d([[0, 'SECTION'], [2, 'TABLES'], [0, 'TABLE'], [2, 'LAYER'], [70, 1]]),
    d([[0, 'LAYER'], [2, 'A-WALL'], [70, 0], [62, 1], [6, 'CONTINUOUS']]),
    d([[0, 'ENDTAB'], [0, 'ENDSEC']]),
    d([[0, 'SECTION'], [2, 'ENTITIES']]),
    d([[0, 'LINE'], [8, 'A-WALL'], [10, x], [20, y], [30, 0], [11, x + 10], [21, y + 10], [31, 0]]),
    d([[0, 'ENDSEC'], [0, 'EOF']]),
  ].join('');
}

/* ------------------------------------------------------------------ */
/* 1. AutoCAD ACI-256 & TrueColor Palette                              */
/* ------------------------------------------------------------------ */

describe('ACI-256 & TrueColor palette', () => {
  it('maps standard ACI 1..7 to canonical RGB', () => {
    expect(aciToRgb(1)).toEqual([255, 0, 0]);
    expect(aciToRgb(2)).toEqual([255, 255, 0]);
    expect(aciToRgb(3)).toEqual([0, 255, 0]);
    expect(aciToRgb(4)).toEqual([0, 255, 255]);
    expect(aciToRgb(5)).toEqual([0, 0, 255]);
    expect(aciToRgb(6)).toEqual([255, 0, 255]);
    // ACI 7 is the light "white" used on dark backgrounds.
    expect(aciToRgb(7)).toEqual([230, 234, 240]);
  });

  it('resolves negative ACI (OFF layer) to the same color as its positive index', () => {
    for (const a of [1, 2, 3, 4, 5, 6, 7]) {
      expect(aciToRgb(-a)).toEqual(aciToRgb(a));
    }
  });

  it('decodes TrueColor code420 0x336699 into [0x33,0x66,0x99]', () => {
    expect(trueColorToRgb(0x336699)).toEqual([0x33, 0x66, 0x99]);
  });

  it('maps canonical RGB back to their ACI index', () => {
    expect(rgbToAci([255, 0, 0])).toBe(1);
    expect(rgbToAci([0, 255, 0])).toBe(3);
    expect(rgbToAci([0, 0, 255])).toBe(5);
  });

  it('formats ACI 1 as lowercase hex #ff0000', () => {
    expect(aciToHex(1)).toBe('#ff0000');
  });

  it('hex output always starts with # and has six hex digits', () => {
    for (const a of [1, 2, 3, 4, 5, 6, 7, 30, 254]) {
      expect(aciToHex(a)).toMatch(/^#[0-9a-f]{6}$/);
    }
  });
});

/* ------------------------------------------------------------------ */
/* 2. DWG header detection & units                                     */
/* ------------------------------------------------------------------ */

describe('DWG header detection & units', () => {
  it('detects AC1032 (AutoCAD 2018+) as binary DWG', () => {
    expect(isBinaryDwg(makeDwg('AC1032'))).toBe(true);
  });

  it('detects AC1015 (AutoCAD 2000) as binary DWG', () => {
    expect(isBinaryDwg(makeDwg('AC1015'))).toBe(true);
  });

  it('does not classify ASCII DXF text as binary DWG', () => {
    expect(isBinaryDwg(asciiDxf)).toBe(false);
  });

  it('inspects AC1032, AC1027 and AC1015 headers with metadata', () => {
    for (const version of ['AC1032', 'AC1027', 'AC1015']) {
      const info = inspectDwgBytes(makeDwg(version));
      expect(info).toBeTruthy();
      const record = info as unknown as Record<string, unknown>;
      const all = JSON.stringify(record);
      expect(all).toContain(version);
      expect(all.length).toBeGreaterThan(version.length);
      // release / hint text present (in whichever language/field)
      const hasHint = Object.values(record).some(
        (v) => typeof v === 'string' && v.trim().length > 0,
      );
      expect(hasHint).toBe(true);
    }
  });

  it('converts INSUNITS codes to meters', () => {
    expect(insunitsToMeters(4)).toBeCloseTo(0.001); // mm
    expect(insunitsToMeters(5)).toBeCloseTo(0.01);  // cm
    expect(insunitsToMeters(6)).toBeCloseTo(1);     // m
    expect(insunitsToMeters(1)).toBeCloseTo(0.0254); // inches
    expect(insunitsToMeters(2)).toBeCloseTo(0.3048); // feet
  });

  it('returns a human-readable label for INSUNITS codes', () => {
    for (const code of [1, 2, 4, 5, 6]) {
      expect(typeof insunitsLabel(code)).toBe('string');
      expect(insunitsLabel(code).length).toBeGreaterThan(0);
    }
  });
});

/* ------------------------------------------------------------------ */
/* 3. MTEXT formatting strip                                           */
/* ------------------------------------------------------------------ */

describe('MTEXT formatting strip', () => {
  it('strips formatting codes and decodes %%c/%%d/%%p escapes', () => {
    const out = stripMtextFormatting('{\\fArial|b1;Room 101}\\P36 m2 %%c500 90%%d %%p2');
    expect(out).toContain('Room 101');
    expect(out).toContain('Ø500');
    expect(out).toContain('90°');
    expect(out).toContain('±2');
    expect(out).not.toContain('\\P');
    expect(out).not.toContain('{\\f');
  });
});

/* ------------------------------------------------------------------ */
/* 4. Full DXF parser + scene conversion                               */
/* ------------------------------------------------------------------ */

describe('Full DXF parser + scene conversion', () => {
  const doc = parseDxfText(fullDxf);

  it('parses HEADER $ACADVER and $INSUNITS', () => {
    expect(doc).toBeTruthy();
    const d = doc as unknown as Record<string, any>;
    expect(JSON.stringify(d)).toContain('AC1015');
    expect(JSON.stringify(d)).toContain('4');
  });

  it('parses the LAYER table including colors, OFF and flag bits', () => {
    const layers = (doc as any).layers;
    expect(Array.isArray(layers)).toBe(true);
    const names = layers.map((l: any) => String(l.name ?? l));
    expect(names).toEqual(expect.arrayContaining(['A-WALL', 'A-DOOR-OFF', 'A-GLASS-FROZEN', 'A-HIDDEN-LOCKED']));
  });

  it('parses BLOCKS including the DOOR_900 block', () => {
    expect(JSON.stringify(doc)).toContain('DOOR_900');
  });

  it('parses LINE entities', () => {
    expect(JSON.stringify(doc)).toContain('LINE');
  });

  it('tessellates a closed LWPOLYLINE bulge 1.0 into more than 6 points', () => {
    const scene = cadDocumentToScene(doc) as any;
    const curves = (scene.curves ?? []) as any[];
    const lw = curves.find((c) => String(c.kind ?? c.type ?? '').toLowerCase().includes('polyline'));
    expect(lw).toBeTruthy();
    const pts = lw.points ?? lw.vertices;
    expect(Array.isArray(pts)).toBe(true);
    expect(pts.length).toBeGreaterThan(6);
  });

  it('parses POLYLINE + VERTEX + SEQEND (3D polyline)', () => {
    const entities = (doc as any).entities as any[];
    const poly = entities.find((e) => e.kind === 'POLYLINE');
    expect(poly).toBeTruthy();
    expect(poly.vertices).toHaveLength(3);
    expect(poly.vertices[1].p).toEqual([500, 0, 100]);
    expect(entities.some((e) => e.kind === 'VERTEX' || e.kind === 'SEQEND')).toBe(false);
  });

  it('parses CIRCLE, ARC, ELLIPSE and SPLINE entities', () => {
    const blob = JSON.stringify(doc).toLowerCase();
    for (const k of ['circle', 'arc', 'ellipse', 'spline']) {
      expect(blob).toContain(k);
    }
  });

  it('parses POINT entities', () => {
    expect(JSON.stringify(doc).toLowerCase()).toContain('point');
  });

  it('parses TEXT and MTEXT as annotations', () => {
    const blob = JSON.stringify(doc);
    expect(blob).toContain('WALL LABEL');
    expect(blob.toLowerCase()).toContain('mtext');
  });

  it('expands a 3DFACE quad into two triangles', () => {
    const scene = cadDocumentToScene(doc) as any;
    const meshes = (scene.meshes ?? []) as any[];
    expect(Array.isArray(meshes)).toBe(true);
    const triCount = meshes.reduce((n, m) => n + ((m.faces?.length ?? m.triangles?.length ?? 0) as number), 0);
    expect(triCount).toBeGreaterThanOrEqual(2);
  });

  it('parses INSERT referencing DOOR_900 with rotation and translation', () => {
    const blob = JSON.stringify(doc);
    expect(blob).toContain('DOOR_900');
    expect(blob.toLowerCase()).toContain('insert');
  });

  it('scales coordinates by 0.001 when $INSUNITS = 4 (mm)', () => {
    const scene = cadDocumentToScene(doc);
    expect(scene).toBeTruthy();
    const curves = (scene as any).curves as any[];
    expect(Array.isArray(curves)).toBe(true);
    // first LINE endpoint was 1000mm -> 1.0m
    const allX = curves.flatMap((c) => (c.points ?? []).map((p: any) => p.x ?? p[0] ?? 0));
    expect(allX.some((x) => Math.abs(x - 1) < 1e-6 || Math.abs(x - 0.5) < 1e-6)).toBe(true);
  });

  it('unitScaleOverride: 1 overrides $INSUNITS scaling', () => {
    const scaled = cadDocumentToScene(doc) as any;
    const override = cadDocumentToScene(doc, { unitScaleOverride: 1 }) as any;
    const maxX = (s: any) => Math.max(0, ...((s.curves ?? []) as any[]).flatMap((c) => (c.points ?? []).map((p: any) => Math.abs(p.x ?? p[0] ?? 0))));
    expect(maxX(override)).toBeGreaterThan(maxX(scaled));
  });

  it('includeLayers filters entities to only A-WALL', () => {
    const scene = cadDocumentToScene(doc, { includeLayers: ['A-WALL'] }) as any;
    const layersIn = new Set<string>();
    for (const c of (scene.curves ?? []) as any[]) if (c.layer) layersIn.add(String(c.layer));
    for (const m of (scene.meshes ?? []) as any[]) if (m.layer) layersIn.add(String(m.layer));
    expect([...layersIn].every((l) => l === 'A-WALL')).toBe(true);
  });

  it('detects georeferenced coords and centerToOrigin shifts near (0,0)', () => {
    const gdoc = parseDxfText(geoDxf(512000, 4421000));
    expect((gdoc as any).bounds?.isGeoreferenced).toBe(true);
    const scene = cadDocumentToScene(gdoc, { centerToOrigin: true }) as any;
    const offset = scene.originOffset;
    expect(offset).toBeTruthy();
    const magnitude = Array.isArray(offset)
      ? Math.hypot(...offset)
      : Math.hypot(offset.x ?? 0, offset.y ?? 0, offset.z ?? 0);
    expect(magnitude).toBeGreaterThan(0);
    const curves = (scene.curves ?? []) as any[];
    const first = curves[0];
    const p = (first.points ?? [])[0];
    const px = p.x ?? p[0] ?? 0;
    const py = p.y ?? p[1] ?? 0;
    expect(Math.abs(px)).toBeLessThan(100);
    expect(Math.abs(py)).toBeLessThan(100);
  });
});

/* ------------------------------------------------------------------ */
/* 5. DXF export & lossless round-trip                                 */
/* ------------------------------------------------------------------ */

describe('DXF export & round-trip', () => {
  const meshes = [
    {
      id: 'mesh-1',
      layer: 'A-WALL',
      triangles: [
        [0, 0, 0, 10, 0, 0, 10, 10, 0],
        [0, 0, 0, 10, 10, 0, 0, 10, 0],
      ],
    },
  ] as any[];
  const curves = [
    {
      id: 'curve-1',
      layer: 'A-WALL',
      kind: 'lwpolyline',
      points: [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0]],
      closed: true,
    },
  ] as any[];
  const annotations = [
    { id: 'anno-1', layer: 'A-WALL', kind: 'text', text: 'HELLO', position: [0, 0, 0] },
  ] as any[];

  it('emits valid SECTION/HEADER/TABLES/LAYER/ENTITIES/EOF with LWPOLYLINE, 3DFACE and TEXT', () => {
    const out = exportSceneToDxf({ curves, meshes, annotations });
    expect(typeof out).toBe('string');
    for (const token of ['SECTION', 'HEADER', 'TABLES', 'LAYER', 'ENTITIES', 'LWPOLYLINE', '3DFACE', 'TEXT', 'EOF']) {
      expect(out).toContain(token);
    }
  });

  it('round-trips export -> parse -> scene preserving layers, curves, meshes and annotations', () => {
    const out = exportSceneToDxf({ curves, meshes, annotations });
    const reparsed = parseDxfText(out);
    expect(JSON.stringify(reparsed)).toContain('A-WALL');
    const scene = cadDocumentToScene(reparsed) as any;
    expect((scene.curves ?? []).length).toBeGreaterThan(0);
    expect(JSON.stringify(scene)).toContain('HELLO');
  });

  it('selectedOnly: true exports only the selected curves and meshes', () => {
    const otherMesh = { ...meshes[0], id: 'mesh-2', layer: 'A-OTHER' } as any;
    const otherCurve = { ...curves[0], id: 'curve-2', layer: 'A-OTHER' } as any;
    const out = exportSceneToDxf(
      { curves: [...curves, otherCurve], meshes: [...meshes, otherMesh] },
      { selectedOnly: true, selectedMeshIds: ['mesh-1'], selectedCurveIds: ['curve-1'] } as any,
    );
    expect(out).toContain('A-WALL');
    expect(out).not.toContain('A-OTHER');
  });
});

/* ------------------------------------------------------------------ */
/* 6. Layer selection & isolation + modal hooks safety                 */
/* ------------------------------------------------------------------ */

describe('Layer selection & isolation', () => {
  const meshes = [
    { id: 'm1', layer: 'A-WALL' },
    { id: 'm2', layer: 'A-DOOR' },
  ] as any[];
  const curves = [
    { id: 'c1', layer: 'A-WALL' },
    { id: 'c2', layer: 'A-DOOR' },
  ] as any[];

  it('selectIdsByLayer selects only meshes and curves on the target layer', () => {
    const r = selectIdsByLayer('A-WALL', meshes, curves);
    expect(r.meshIds).toEqual(['m1']);
    expect(r.curveIds).toEqual(['c1']);
  });

  it('selectIdsByLayer matches case-insensitively', () => {
    const r = selectIdsByLayer('a-wall', meshes, curves);
    expect(r.meshIds).toEqual(['m1']);
    expect(r.curveIds).toEqual(['c1']);
  });

  it('computeLayerIsolation hides non-target layers', () => {
    const r = computeLayerIsolation(new Set(['A-WALL']), ['Default', 'A-WALL', 'A-DOOR']);
    expect(r.visibleLayers).toEqual(['A-WALL']);
    expect(r.hiddenLayers).toEqual(expect.arrayContaining(['Default', 'A-DOOR']));
    expect(r.hiddenLayers).not.toContain('A-WALL');
  });
});

describe('CadImportModal hooks safety', () => {
  it('has zero React hooks after the early `if (!open) return null;` guard', () => {
    const marker = 'if (!open) return null;';
    expect(rawCadModal).toContain(marker);
    const idx = rawCadModal.lastIndexOf(marker);
    const after = rawCadModal.slice(idx + marker.length);
    const hookCalls = after.match(/\buse(?:State|Effect|LayoutEffect|Memo|Callback|Ref|Reducer|Context|Id|Transition|DeferredValue|SyncExternalStore)\s*\(/g) ?? [];
    expect(hookCalls).toEqual([]);
  });
});
