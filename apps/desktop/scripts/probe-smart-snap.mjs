// Synthetic module probe, no DOM, GPU, desktop or external modeller required.
// From apps/desktop: node scripts/probe-smart-snap.mjs [--check] [--scale]
import { createServer } from "vite";
import { OrthographicCamera, Vector3 } from "three";
import { isDeepStrictEqual } from "node:util";

const vite = await createServer({
  configFile: false, appType: "custom",
  server: { middlewareMode: true, watch: null, hmr: false },
  optimizeDeps: { noDiscovery: true },
});

try {
  const { buildCurveSegments, buildSnapCandidates, findOsnapHit } =
    await vite.ssrLoadModule("/src/viewport/osnap.ts");
  let id = 0;
  const line = (a, b) => ({
    id: "probe-" + ++id, kind: "Line", closed: false,
    points: [a, b].map(([x, y, z = 0]) => ({ x, y, z })),
  });
  function prepare(curves, modes, { mouse = [500, 500], z = 0, prev = null, four = false, meshes = [] } = {}) {
    const camera = new OrthographicCamera(-5, 5, 5, -5, 0.1, 10000);
    camera.position.z = z + 10;
    const kinds = ["end", "point", "mid", "near", "cen", "int", "perp", "quad", "tan", "grid"];
    const context = {
      aids: { osnap: true, osnapFilters: Object.fromEntries(kinds.map(k => [k, modes.includes(k)])) },
      panes: new Map([["top", { camera, target: new Vector3(0, 0, z) }]]),
      canvasWrapEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 1000, height: 1000 }) },
      layout: four ? "4view" : "single", options: { modelingAids: { osnapRadiusPx: 14 } },
      snapCandidates: buildSnapCandidates(meshes, curves, new Set()),
      snapSegments: buildCurveSegments(curves), prevPoint: prev,
    };
    return (dx = 0) => findOsnapHit(mouse[0] + dx, mouse[1], "top", context);
  }
  function pick(...args) {
    const hit = prepare(...args)();
    return hit ? [hit.kind, ...hit.point] : null;
  }

  const rows = [];
  function record(name, got, expected) {
    rows.push({ name, got, expected, pass: isDeepStrictEqual(got, expected) });
  }
  const a = line([0, 0], [1, 0]), end = ["End", 0, 0, 0];
  record("S1 offset", pick([a, line([.06, 0, .00001], [.06, 1, .00001])], ["end"]), end);
  record("S1 overlap", pick([a, line([0, 0, 2], [1, 0, 2])], ["end"]), ["End", 0, 0, 2]);
  record("S2 outside", pick([a], ["perp"], { prev: [-1, 1, 0] }), null);
  record("S2 perpendicular", pick([a], ["perp"], { prev: [0, 1, 0] }), ["Perp", 0, 0, 0]);
  record("S3 pane", pick([line([5.04, 0], [5.04, 1])], ["end"], { four: true, mouse: [499, 250] }), null);
  const base = line([-1, 0], [1, 0]);
  const cross = z => pick([base, line([0, -1, z], [0, 1, z])], ["int"]);
  record("S4 different floors", cross(.0004), null);
  record("S4 same floor", cross(0), ["Int", 0, 0, 0]);
  const offset = line([.13, 0], [.13, 1]);
  record("S5 midpoint", pick([base, offset], ["mid", "end"]), ["Mid", 0, 0, 0]);
  record("S5 endpoint filter", pick([base, offset], ["end"]), ["End", .13, 0, 0]);
  const rows550 = Array.from({ length: 550 }, (_, i) => line([(i + 1) / 200, 1], [(i + 1) / 200, 2]));
  record("S6 last", pick([...rows550, a], ["end"]), end);
  record("S6 first", pick([a, ...rows550], ["end"]), end);
  const roof = line([-1, 0, 80], [1, 0, 80]);
  record("S7 first", pick([roof], ["near"], { z: 80 }), ["Near", 0, 0, 80]);
  record("S7 next", pick([roof], ["near"], { z: 80, prev: [1, 1, 80] }), ["Near", 0, 0, 80]);

  // Optional large-scene checks: report cold setup and hot picks separately.
  const scale = [];
  if (process.argv.includes("--scale")) {
    for (const z of [55.999, 56, 56.001, 80]) {
      record("S7 height " + z, pick([line([-1, 0, z], [1, 0, z])], ["near"], { z }), ["Near", 0, 0, z]);
    }
    for (const n of [63, 64]) {
      const outside = Array.from({ length: n }, (_, i) => line([.15 + i / 1e4, -1], [.15 + i / 1e4, 1]));
      record("S7 clutter " + n, pick([...outside, line([-1, 0, 1], [1, 0, 1])], ["near"], { z: 1 }), ["Near", 0, 0, 1]);
    }
    for (const n of [549, 550, 5000, 50000]) {
      const background = Array.from({ length: n }, (_, i) => line([(i + 1) * 4 / n, 1], [(i + 1) * 4 / n, 2]));
      for (const [mode, target, z] of [["end", a, 0], ["near", roof, 80]]) {
        for (const first of [true, false]) {
          const curves = first ? [target, ...background] : [...background, target];
          const start = performance.now();
          const query = prepare(curves, [mode], { z });
          const prepareMs = performance.now() - start;
          for (let i = 0; i < 20; i++) query(i % 4);
          const samples = [];
          let misses = 0;
          for (let i = 0; i < 100; i++) {
            const dx = i % 4;
            const t = performance.now();
            const hit = query(dx);
            samples.push(performance.now() - t);
            if (!hit || hit.kind.toLowerCase() !== mode ||
                Math.hypot(hit.point[0] - (mode === "end" ? 0 : dx / 100), hit.point[1], hit.point[2] - z) > 1e-9) misses++;
          }
          samples.sort((a, b) => a - b);
          const name = [mode === "end" ? "S6" : "S7", mode, n, first ? "first" : "last"].join(" ");
          record(name, misses, 0);
          scale.push({ name, prepareMs, p50Ms: samples[49], p95Ms: samples[94], misses });
        }
      }
    }
  }

  // Diagnostics only: the stateless solver cannot show frame history or establish mesh visibility.
  const probes = [.49, .50, .51].map(gap => {
    const front = line([gap / 100, 0, 3], [gap / 100, 1, 3]);
    const z = [.23, .27, .23, .27].map(dx => pick([a, front], ["end"], { mouse: [500 + dx, 500] })?.[3]);
    return { gap, z };
  });
  const cover = { id: "cover", positions: [[-2, -1, 2], [2, -1, 2], [0, 2, 2]], indices: [0, 1, 2] };
  const behindTriangle = pick([a], ["end"], { meshes: [cover] });
  const failures = rows.filter(row => !row.pass).map(row => row.name);
  console.log(JSON.stringify({ rows, scale, diagnostics: { probes, behindTriangle }, failures }, null, 2));
  if (process.argv.includes("--check") && failures.length) process.exitCode = 1;
} finally {
  await vite.close();
}
