/*
 * Q-16B: `.tomo3d.json` v2 project serializer/deserializer.
 *
 * Covers the v2 envelope, NaN/Infinity sanitization, round-trip of
 * the full scene (meshes, curves, layers, blueprint, annotations,
 * CPlane, named views, lights, display mode, options), v1
 * `.blueprint.json` auto-migration, and never-throw error handling.
 */
import { describe, expect, it, vi } from "vitest";
import {
  TOMO3D_PROJECT_SCHEMA_VERSION,
  buildTomo3DProject,
  deserializeTomo3DProject,
  isTomo3DProjectFileName,
  tomo3DProjectFileName,
  serializeTomo3DProject,
  serializeTomo3DProjectStrict,
  type Tomo3DProjectState,
} from "../core/projectIO";
import type { BlueprintGraph, CurveData, TriMeshData } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* fixtures                                                            */
/* ------------------------------------------------------------------ */

function sampleMesh(): TriMeshData {
  return {
    id: "mesh-1",
    name: "Tower",
    layer: "Architecture",
    color: [198, 110, 58],
    positions: [
      [0, 0, 0],
      [10, 0, 0],
      [0, 10, 5],
    ],
    normals: [
      [0, 0, 1],
      [0, 0, 1],
      [0, 0, 1],
    ],
    indices: [0, 1, 2],
    edges: [[0, 1, 2]],
    opacity: 0.9,
    roughness: 0.4,
    metalness: 0.1,
  };
}

function sampleCurve(): CurveData {
  return {
    id: "crv-1",
    name: "Profile",
    layer: "Curves",
    color: [61, 211, 245],
    points: [
      { x: 0, y: 0, z: 0 },
      { x: 5, y: 5, z: 0 },
    ],
    closed: false,
    kind: "Polyline",
  };
}

function sampleGraph(): BlueprintGraph {
  return {
    version: "1.0",
    name: "Tower Blueprint",
    description: "test graph",
    nodes: [
      {
        id: "n1",
        kind: "solid.box",
        position: [120, 160],
        params: { width: { kind: "Float", value: 10 } },
        label: "Box",
      },
    ],
    wires: [{ id: "w1", from_node: "n1", from_pin: "out", to_node: "n1", to_pin: "in" }],
  };
}

function sampleState(): Tomo3DProjectState {
  return {
    name: "Tower Project",
    savedAt: "2026-01-02T03:04:05.000Z",
    meshes: [sampleMesh()],
    curves: [sampleCurve()],
    layers: [
      { name: "Default", color: [150, 160, 175] },
      { name: "Architecture", color: [140, 165, 195] },
      { name: "Curves", color: [61, 211, 245] },
    ],
    activeLayer: "Architecture",
    blueprint: sampleGraph(),
    commentGroups: [
      { id: "g1", label: "Massing", nodeIds: ["n1"], x: 10, y: 20, width: 300, height: 200, color: "#3d5a80" },
    ],
    annotations: [
      { id: "a1", kind: "text", value: "Hello", insertion: { x: 1, y: 2, z: 3 }, height: 2 },
    ],
    layoutSheet: {
      paperSize: "A3",
      project: "Tower",
      scale: "1:50",
      date: "2026-01-02",
      drawingNo: "A-201",
      details: [{ id: "d1", name: "Plan", view: "top", scale: 50 }],
    },
    namedViews: [
      { id: "v1", name: "Hero", position: [30, -30, 20], target: [0, 0, 0], createdAt: 12345 },
    ],
    cplane: { name: "World Top", origin: [1, 2, 3], xAxis: [1, 0, 0], yAxis: [0, 2, 0] },
    lights: [
      {
        id: "l1",
        name: "Sun",
        kind: "DirectionalLight",
        position: [40, -30, 60],
        target: [0, 0, 0],
        color: "#ffffff",
        intensity: 2.2,
        distance: 0,
        angleDeg: 45,
        enabled: true,
        castShadow: true,
      },
    ],
    displayMode: "arctic",
  };
}

function parseSerialized(text: string): Record<string, unknown> {
  return JSON.parse(text) as Record<string, unknown>;
}

/* ------------------------------------------------------------------ */
/* v2 envelope + defaults                                              */
/* ------------------------------------------------------------------ */

describe("projectIO v2 envelope", () => {
  it("exports schema version 2", () => {
    expect(TOMO3D_PROJECT_SCHEMA_VERSION).toBe(2);
  });

  it("serializes a full v2 envelope", () => {
    const parsed = parseSerialized(serializeTomo3DProject(sampleState()));
    expect(parsed["schemaVersion"]).toBe(2);
    expect(parsed["app"]).toBe("TOMO3D");
    expect(parsed["name"]).toBe("Tower Project");
    expect(typeof parsed["savedAt"]).toBe("string");
    expect(Number.isFinite(Date.parse(parsed["savedAt"] as string))).toBe(true);
    expect(Array.isArray(parsed["meshes"])).toBe(true);
    expect(Array.isArray(parsed["curves"])).toBe(true);
    expect(Array.isArray(parsed["layers"])).toBe(true);
    expect(parsed["activeLayer"]).toBe("Architecture");
    expect(parsed["blueprint"]).toMatchObject({ name: "Tower Blueprint" });
  });

  it("preserves a valid savedAt and replaces an invalid one", () => {
    const good = parseSerialized(
      serializeTomo3DProject({ ...sampleState(), savedAt: "2020-05-06T07:08:09.000Z" }),
    );
    expect(good["savedAt"]).toBe("2020-05-06T07:08:09.000Z");
    const bad = parseSerialized(serializeTomo3DProject({ savedAt: "not-a-date" }));
    expect(Number.isFinite(Date.parse(bad["savedAt"] as string))).toBe(true);
  });

  it("defaults the project name from the blueprint, then to Untitled", () => {
    expect(parseSerialized(serializeTomo3DProject({ blueprint: sampleGraph() }))["name"]).toBe(
      "Tower Blueprint",
    );
    expect(parseSerialized(serializeTomo3DProject({}))["name"]).toBe("Untitled");
    expect(parseSerialized(serializeTomo3DProject(null))["name"]).toBe("Untitled");
    expect(parseSerialized(serializeTomo3DProject(undefined))["name"]).toBe("Untitled");
  });

  it("always produces a parseable minimal project for empty state", () => {
    const result = deserializeTomo3DProject(serializeTomo3DProject({}));
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.migratedFromV1).toBe(false);
      expect(result.project.meshes).toEqual([]);
      expect(result.project.curves).toEqual([]);
      expect(result.project.layers).toEqual([{ name: "Default", color: [150, 160, 175] }]);
      expect(result.project.activeLayer).toBe("Default");
      expect(result.project.blueprint.nodes.length).toBeGreaterThan(0);
    }
  });
});

/* ------------------------------------------------------------------ */
/* sanitization                                                        */
/* ------------------------------------------------------------------ */

describe("projectIO sanitization", () => {
  it("sanitizes NaN/Infinity in mesh positions to 0", () => {
    const mesh = sampleMesh();
    mesh.positions = [
      [Number.NaN, Infinity, 1],
      [-Infinity, 2, 3],
    ];
    const text = serializeTomo3DProject({ meshes: [mesh] });
    expect(text).not.toContain("NaN");
    expect(text).not.toContain("Infinity");
    const parsed = parseSerialized(text);
    const meshes = parsed["meshes"] as TriMeshData[];
    expect(meshes[0]?.positions).toEqual([
      [0, 0, 1],
      [0, 2, 3],
    ]);
  });

  it("sanitizes NaN in curve points and blueprint params", () => {
    const curve = sampleCurve();
    curve.points = [{ x: Number.NaN, y: Infinity, z: -Infinity }];
    const graph = sampleGraph();
    graph.nodes[0]!.params["width"] = { kind: "Float", value: Number.NaN };
    const result = deserializeTomo3DProject(
      serializeTomo3DProject({ curves: [curve], blueprint: graph }),
    );
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.project.curves[0]?.points).toEqual([{ x: 0, y: 0, z: 0 }]);
      expect(result.project.blueprint.nodes[0]?.params["width"]).toEqual({
        kind: "Float",
        value: 0,
      });
    }
  });

  it("generates ids/names for malformed meshes and drops non-object entries", () => {
    const state = {
      meshes: [{ positions: [[1, 2, 3]] }, "junk", null, { id: "", name: 42 }],
      layers: [{ name: "Default", color: [1, 2, 3] }],
    } as unknown as Tomo3DProjectState;
    const result = deserializeTomo3DProject(serializeTomo3DProject(state));
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.project.meshes).toHaveLength(2);
      expect(result.project.meshes[0]?.id).toBe("mesh_1");
      expect(result.project.meshes[0]?.name).toBe("Mesh 1");
      expect(result.project.meshes[1]?.id).toBe("mesh_4");
      expect(result.project.meshes[0]?.positions).toEqual([[1, 2, 3]]);
    }
  });

  it("truncates float indices and zeroes invalid indices", () => {
    const mesh = sampleMesh();
    mesh.indices = [0.9, -1.2, Number.NaN] as unknown as number[];
    const result = deserializeTomo3DProject(serializeTomo3DProject({ meshes: [mesh] }));
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.project.meshes[0]?.indices).toEqual([0, -1, 0]);
  });

  it("falls back to Polyline for invalid curve kinds", () => {
    const curve = { ...sampleCurve(), kind: "BogusKind" } as unknown as CurveData;
    const result = deserializeTomo3DProject(serializeTomo3DProject({ curves: [curve] }));
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.project.curves[0]?.kind).toBe("Polyline");
  });

  it("dedupes layers and falls back when the active layer is absent", () => {
    const project = buildTomo3DProject({
      layers: [
        { name: "Default", color: [1, 2, 3] },
        { name: "Default", color: [9, 9, 9] },
        { name: "Other", color: [4, 5, 6] },
      ],
      activeLayer: "Missing",
    });
    expect(project.layers.map((l) => l.name)).toEqual(["Default", "Other"]);
    expect(project.layers[0]?.color).toEqual([1, 2, 3]);
    expect(project.activeLayer).toBe("Default");
  });

  it("omits an invalid display mode instead of inventing one", () => {
    const state = { displayMode: "bogus" } as unknown as Tomo3DProjectState;
    const project = buildTomo3DProject(state);
    expect(project.displayMode).toBeUndefined();
    expect("displayMode" in project).toBe(false);
  });

  it("survives circular references in options", () => {
    const options: Record<string, unknown> = { units: "mm" };
    options["self"] = options;
    const state = { options } as unknown as Tomo3DProjectState;
    const text = serializeTomo3DProject(state);
    const parsed = parseSerialized(text);
    const opts = parsed["options"] as Record<string, unknown>;
    expect(opts["units"]).toBe("mm");
    expect(opts["self"]).toBeNull();
  });

  it("normalizes a non-unit CPlane basis to orthonormal axes", () => {
    const result = deserializeTomo3DProject(
      serializeTomo3DProject({
        cplane: { name: "Skew", origin: [1, 2, 3], xAxis: [2, 0, 0], yAxis: [0, 5, 0] },
      }),
    );
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.project.cplane?.xAxis).toEqual([1, 0, 0]);
      expect(result.project.cplane?.yAxis).toEqual([0, 1, 0]);
      expect(result.project.cplane?.origin).toEqual([1, 2, 3]);
      expect(result.project.cplane?.name).toBe("Skew");
    }
  });

  it("repairs a degenerate (parallel-axis) CPlane", () => {
    const project = buildTomo3DProject({
      cplane: { name: "Bad", origin: [0, 0, 0], xAxis: [1, 0, 0], yAxis: [3, 0, 0] },
    });
    expect(project.cplane).toBeDefined();
    const dot =
      (project.cplane?.xAxis[0] ?? 0) * (project.cplane?.yAxis[0] ?? 0) +
      (project.cplane?.xAxis[1] ?? 0) * (project.cplane?.yAxis[1] ?? 0) +
      (project.cplane?.xAxis[2] ?? 0) * (project.cplane?.yAxis[2] ?? 0);
    expect(Math.abs(dot)).toBeLessThan(1e-9);
  });

  it("sanitizes lights: invalid kind and NaN intensity fall back to defaults", () => {
    const lights = [
      { id: "l9", kind: "Laser", intensity: Number.NaN, distance: -5, angleDeg: 999 },
    ] as unknown as Tomo3DProjectState["lights"];
    const project = buildTomo3DProject({ lights });
    expect(project.lights).toHaveLength(1);
    expect(project.lights?.[0]?.kind).toBe("PointLight");
    expect(project.lights?.[0]?.intensity).toBe(1.2);
    expect(project.lights?.[0]?.distance).toBe(0);
    expect(project.lights?.[0]?.angleDeg).toBeLessThanOrEqual(179);
  });

  it("drops invalid annotations and sanitizes the valid ones", () => {
    const annotations = [
      { id: "ok", kind: "text", value: "Hi", insertion: { x: Number.NaN, y: 1, z: 2 }, height: 1 },
      { id: "bad-kind", kind: "nope" },
      { kind: "dot", position: { x: 0, y: 0, z: 0 }, radius: 1 },
      "junk",
    ] as unknown as Tomo3DProjectState["annotations"];
    const result = deserializeTomo3DProject(serializeTomo3DProject({ annotations }));
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.project.annotations).toHaveLength(1);
      const ann = result.project.annotations?.[0] as { insertion: { x: number } };
      expect(ann.insertion.x).toBe(0);
    }
  });

  it("fills missing ids on named views and comment groups", () => {
    const project = buildTomo3DProject({
      namedViews: [{ name: "A", position: [0, 0, 10], target: [0, 0, 0], createdAt: 7 } as never],
      commentGroups: [{ label: "G", nodeIds: ["n1"], x: 1, y: 2, width: 3, height: 4 } as never],
    });
    expect(project.namedViews?.[0]?.id).toBe("view_1");
    expect(project.namedViews?.[0]?.createdAt).toBe(7);
    expect(project.commentGroups?.[0]?.id).toBe("group_1");
    expect(project.commentGroups?.[0]?.color).toBeTruthy();
  });

  it("defaults an invalid layout sheet paper size to A4 with one detail", () => {
    const layoutSheet = { paperSize: "Tabloid", details: [] } as unknown as Tomo3DProjectState["layoutSheet"];
    const project = buildTomo3DProject({ layoutSheet });
    expect(project.layoutSheet?.paperSize).toBe("A4");
    expect(project.layoutSheet?.details).toHaveLength(1);
    expect(project.layoutSheet?.details[0]?.view).toBe("top");
  });
});

/* ------------------------------------------------------------------ */
/* round-trip                                                          */
/* ------------------------------------------------------------------ */

describe("projectIO v2 round-trip", () => {
  it("keeps intentionally blank drawing title fields on save and reopen", () => {
    const state = sampleState();
    const layoutSheet = { ...state.layoutSheet!, project: "", drawingNo: "", date: "", scale: "" };
    const result = deserializeTomo3DProject(serializeTomo3DProject({ ...state, layoutSheet }));
    expect(result.ok && result.project.layoutSheet).toEqual(layoutSheet);
  });
  it("round-trips the full scene state", () => {
    const state = sampleState();
    const result = deserializeTomo3DProject(serializeTomo3DProject(state));
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.migratedFromV1).toBe(false);
    const p = result.project;
    expect(p.name).toBe(state.name);
    expect(p.savedAt).toBe(state.savedAt);
    expect(p.meshes).toEqual(state.meshes);
    expect(p.curves).toEqual(state.curves);
    expect(p.layers).toEqual(state.layers);
    expect(p.activeLayer).toBe(state.activeLayer);
    expect(p.blueprint).toEqual(state.blueprint);
    expect(p.commentGroups).toEqual(state.commentGroups);
    expect(p.annotations).toEqual(state.annotations);
    expect(p.layoutSheet).toEqual(state.layoutSheet);
    expect(p.namedViews).toEqual(state.namedViews);
    expect(p.lights).toEqual(state.lights);
    expect(p.displayMode).toBe("arctic");
    // CPlane yAxis [0,2,0] normalizes to [0,1,0]; everything else preserved.
    expect(p.cplane).toEqual({ name: "World Top", origin: [1, 2, 3], xAxis: [1, 0, 0], yAxis: [0, 1, 0] });
  });

  it("keeps v2 minimal files (no optional sections) valid", () => {
    const raw = JSON.stringify({
      schemaVersion: 2,
      app: "TOMO3D",
      savedAt: "2026-01-01T00:00:00.000Z",
      name: "Minimal",
      meshes: [],
      curves: [],
      layers: [{ name: "Dirty", color: [10, 20, 30] }],
      activeLayer: "Dirty",
      blueprint: sampleGraph(),
    });
    const result = deserializeTomo3DProject(raw);
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.project.activeLayer).toBe("Dirty");
      expect(result.project.annotations).toBeUndefined();
      expect(result.project.cplane).toBeUndefined();
      expect(result.project.displayMode).toBeUndefined();
    }
  });
});

/* ------------------------------------------------------------------ */
/* v1 migration                                                        */
/* ------------------------------------------------------------------ */

describe("projectIO v1 migration", () => {
  it("migrates a bare .blueprint.json graph", () => {
    const raw = JSON.stringify(sampleGraph());
    const result = deserializeTomo3DProject(raw);
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.migratedFromV1).toBe(true);
    expect(result.project.schemaVersion).toBe(2);
    expect(result.project.app).toBe("TOMO3D");
    expect(result.project.name).toBe("Tower Blueprint");
    expect(result.project.blueprint).toEqual(sampleGraph());
    expect(result.project.meshes).toEqual([]);
    expect(result.project.layers[0]?.name).toBe("Default");
  });

  it("preserves null node labels from v1 graphs", () => {
    const graph = sampleGraph();
    graph.nodes[0]!.label = null;
    const result = deserializeTomo3DProject(JSON.stringify(graph));
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.project.blueprint.nodes[0]?.label).toBeNull();
  });

  it("migrates a schemaVersion 1 wrapper preserving project fields", () => {
    const raw = JSON.stringify({
      schemaVersion: 1,
      name: "Legacy Project",
      meshes: [sampleMesh()],
      curves: [sampleCurve()],
      layers: [{ name: "Old", color: [1, 1, 1] }],
      activeLayer: "Old",
      blueprint: sampleGraph(),
      displayMode: "wireframe",
    });
    const result = deserializeTomo3DProject(raw);
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.migratedFromV1).toBe(true);
    expect(result.project.meshes).toEqual([sampleMesh()]);
    expect(result.project.activeLayer).toBe("Old");
    expect(result.project.displayMode).toBe("wireframe");
    expect(result.project.blueprint.name).toBe("Tower Blueprint");
  });

  it("fills node params/positions when a v1 graph omits them", () => {
    const raw = JSON.stringify({
      version: "1.0",
      name: "Sparse",
      nodes: [{ id: "n1", kind: "event.on_build" }],
      wires: [],
    });
    const result = deserializeTomo3DProject(raw);
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.project.blueprint.nodes[0]?.params).toEqual({});
      expect(result.project.blueprint.nodes[0]?.position).toEqual([0, 0]);
    }
  });
});

/* ------------------------------------------------------------------ */
/* errors — never throws                                               */
/* ------------------------------------------------------------------ */

describe("projectIO errors", () => {
  it("rejects invalid JSON", () => {
    const result = deserializeTomo3DProject("{not json");
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error).toMatch(/Invalid JSON/);
  });

  it("rejects empty and whitespace-only input", () => {
    expect(deserializeTomo3DProject("").ok).toBe(false);
    expect(deserializeTomo3DProject("   \n  ").ok).toBe(false);
  });

  it("rejects non-object JSON documents", () => {
    for (const raw of ["[1,2,3]", "42", "\"hello\"", "null", "true"]) {
      expect(deserializeTomo3DProject(raw).ok).toBe(false);
    }
  });

  it("rejects unsupported schema versions", () => {
    const result = deserializeTomo3DProject(
      JSON.stringify({ schemaVersion: 3, app: "TOMO3D" }),
    );
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error).toMatch(/Unsupported.*3/);
  });

  it("rejects a v2 file from a different app", () => {
    const result = deserializeTomo3DProject(
      JSON.stringify({ schemaVersion: 2, app: "OtherApp", blueprint: sampleGraph() }),
    );
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error).toMatch(/OtherApp/);
  });

  it("rejects a bare object with no graph and no project fields", () => {
    expect(deserializeTomo3DProject("{}").ok).toBe(false);
    expect(deserializeTomo3DProject(JSON.stringify({ hello: "world" })).ok).toBe(false);
  });

  it("never throws on hostile non-string input", () => {
    for (const junk of [undefined, null, 42, {}, []] as unknown[]) {
      expect(() => deserializeTomo3DProject(junk as string)).not.toThrow();
      expect(deserializeTomo3DProject(junk as string).ok).toBe(false);
    }
  });

  it("repairs malformed v2 sections instead of failing", () => {
    const raw = JSON.stringify({
      schemaVersion: 2,
      app: "TOMO3D",
      meshes: "nope",
      curves: 17,
      layers: null,
      blueprint: "nope",
      displayMode: "bogus",
      cplane: { name: 5 },
    });
    const result = deserializeTomo3DProject(raw);
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.project.meshes).toEqual([]);
      expect(result.project.curves).toEqual([]);
      expect(result.project.layers[0]?.name).toBe("Default");
      expect(result.project.displayMode).toBeUndefined();
      expect(result.project.cplane?.name).toBe("Custom");
    }
  });
});

/* ------------------------------------------------------------------ */
/* filenames                                                           */
/* ------------------------------------------------------------------ */

describe("projectIO filenames", () => {
  it("builds .tomo3d.json names and strips existing extensions", () => {
    expect(tomo3DProjectFileName("Tower")).toBe("Tower.tomo3d.json");
    expect(tomo3DProjectFileName("Tower.tomo3d.json")).toBe("Tower.tomo3d.json");
    expect(tomo3DProjectFileName("old.blueprint.json")).toBe("old.tomo3d.json");
    expect(tomo3DProjectFileName("plain.json")).toBe("plain.tomo3d.json");
  });

  it("keeps an explicitly requested short project extension without appending another", () => {
    expect(tomo3DProjectFileName(" Design.tomo ")).toBe("Design.tomo");
    expect(tomo3DProjectFileName("Tower/West.TOMO")).toBe("Tower-West.TOMO");
    expect(tomo3DProjectFileName(".tomo")).toBe("Untitled.tomo");
    expect(tomo3DProjectFileName("archive.tomo.json")).toBe("archive.tomo.tomo3d.json");
  });

  it("sanitizes illegal filename characters and falls back to Untitled", () => {
    expect(tomo3DProjectFileName("a/b:c*d")).toBe("a-b-c-d.tomo3d.json");
    expect(tomo3DProjectFileName("")).toBe("Untitled.tomo3d.json");
    expect(tomo3DProjectFileName(null)).toBe("Untitled.tomo3d.json");
    expect(tomo3DProjectFileName(undefined)).toBe("Untitled.tomo3d.json");
  });

  it("recognizes project file names", () => {
    expect(isTomo3DProjectFileName("x.tomo3d.json")).toBe(true);
    expect(isTomo3DProjectFileName("x.blueprint.json")).toBe(true);
    expect(isTomo3DProjectFileName("X.TOMO3D.JSON")).toBe(true);
    expect(isTomo3DProjectFileName("model.obj")).toBe(false);
    expect(isTomo3DProjectFileName("scene.json")).toBe(false);
  });
});

describe("S1 strict project save", () => {
  const windowScene = () => ({ meshes:[{...sampleMesh(),name:"Window"}], curves:[sampleCurve()] });
  it("preserves window and profile IDs, layers and geometry; permits intentional empty projects", () => {
    for (const state of [windowScene(), {meshes:[],curves:[]}]) {
      const reopened = deserializeTomo3DProject(serializeTomo3DProjectStrict(state));
      expect(reopened).toMatchObject({ok:true,project:state});
    }
  });
  it("pinpoints invalid coordinates before sanitization", () => {
    const state = windowScene();
    state.meshes[0].positions[2][1] = NaN;
    expect(()=>serializeTomo3DProjectStrict(state)).toThrow(/mesh-1.*positions\[2\]\[1\]/);
    expect(state.meshes[0].positions[2][1]).toBeNaN();
    state.meshes[0].positions[2][1] = 10;
    state.curves[0].points[0].x = Infinity;
    expect(()=>serializeTomo3DProjectStrict(state)).toThrow(/crv-1.*points\[0\].x/);
  });
  it("rejects invalid indices, same-kind duplicate IDs and dangling required references", () => {
    const s = windowScene();
    for (const n of [3,-1,1.5,NaN]) {
      const mesh = {...sampleMesh(),indices:[0,1,n]};
      expect(()=>serializeTomo3DProjectStrict({meshes:[mesh]})).toThrow(/indices\[2\]/);
    }
    expect(()=>serializeTomo3DProjectStrict({meshes:[...s.meshes,sampleMesh()]})).toThrow(/meshes\[1\].id/);
    expect(()=>serializeTomo3DProjectStrict({curves:[...s.curves,sampleCurve()]})).toThrow(/curves\[1\].id/);
    expect(()=>serializeTomo3DProjectStrict({ ...s,subdCages:[{meshId:"missing",cage:null!}] })).toThrow(/meshId/);
    s.curves[0].id=s.meshes[0].id;
    expect(()=>serializeTomo3DProjectStrict(s)).not.toThrow();
  });
  it("does not return a blank project on a serializer exception", () => {
    const state = windowScene();
    const spy = vi.spyOn(JSON,"stringify").mockImplementationOnce(()=>{throw Error("injected failure")});
    try {
      expect(()=>serializeTomo3DProjectStrict(state)).toThrow(/project serialization: injected failure/);
    } finally { spy.mockRestore(); }
    expect(state).toEqual(windowScene());
  });
});

describe("explicit project units", () => {
  for (const schemaVersion of [1, 2]) {
    it(`v${schemaVersion} keeps supported units and rejects explicit invalid units`, () => {
      const read = (options: unknown) => deserializeTomo3DProject(
        JSON.stringify({ schemaVersion, blueprint: { nodes: [], wires: [] }, options }),
      );
      for (const units of ["mm", "cm", "m", "ft", "in"]) {
        const result = read({ units });
        expect(result.ok && result.project.options?.units).toBe(units);
      }
      expect(read(undefined).ok).toBe(true);
      expect(read({}).ok).toBe(true);
      for (const units of ["bogus", "", null, 0, ["m"], "constructor"]) {
        expect(read({ units })).toMatchObject({ ok: false, error: expect.stringContaining("options.units") });
      }
    });
  }
});

describe("explicit schemaVersion cannot silently migrate as v1", () => {
  const graph = { nodes: [], wires: [] };
  it("rejects malformed versions even on a valid graph or project", () => {
    for (const schemaVersion of ["2.1-d3", "", "  ", "Infinity", null, false, [1], {}]) {
      for (const payload of [graph, { blueprint: graph, meshes: [] }]) {
        const result = deserializeTomo3DProject(JSON.stringify({ ...payload, schemaVersion }));
        expect(result.ok).toBe(false);
        if (!result.ok) expect(result.error).toMatch(/schemaVersion/);
      }
    }
  });
  it("preserves unversioned graphs and valid numeric wrappers", () => {
    for (const schemaVersion of [undefined, 1, "1", 2, " 2 "]) {
      const result = deserializeTomo3DProject(JSON.stringify(
        schemaVersion === undefined ? graph : { schemaVersion, blueprint: graph },
      ));
      expect(result.ok).toBe(true);
      if (result.ok) expect(result.migratedFromV1).toBe(Number(schemaVersion) !== 2);
    }
  });
});

describe("TOMO3D project identity migration", () => {
  it("reads old headers and extensions without rewriting the model's own names", () => {
    const old = { ...sampleState(), schemaVersion: 2, app: "OpenRhino-RS", name: "OpenRhino-RS" };
    const result = deserializeTomo3DProject(JSON.stringify(old));
    if (!result.ok) throw Error(result.error);
    const saved = JSON.parse(serializeTomo3DProjectStrict(result.project));
    expect(saved).toMatchObject({ schemaVersion: 2, app: "TOMO3D", name: old.name });
    expect(saved.meshes[0].id).toBe(old.meshes![0].id);
    const reopened = deserializeTomo3DProject(JSON.stringify(saved));
    expect(reopened).toMatchObject({ok: true, project: {app: "TOMO3D", name: old.name}});
    if (reopened.ok) expect(reopened.project).toEqual(result.project);
    expect(isTomo3DProjectFileName("Tower.OPENRHINO.JSON")).toBe(true);
    expect(tomo3DProjectFileName("Tower.openrhino.json")).toBe("Tower.tomo3d.json");
    expect(deserializeTomo3DProject(JSON.stringify({ ...old, app: "unrelated" })).ok).toBe(false);
  });
});
