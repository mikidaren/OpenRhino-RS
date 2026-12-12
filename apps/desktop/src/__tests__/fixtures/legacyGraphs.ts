/*
 * Built-in architectural showcase graphs (File -> Showcase).
 *
 * Six lightweight, 100% browser-compatible BlueprintGraphs built only from
 * nodes already present in catalog.ts / localEval.ts (panel.louvers,
 * transform.set_color, material.pbr, list.array_2d, list.collect_geometry-free
 * exec chains via output.viewport, arch.box_frame / window_bay / fluted_pier /
 * tapered_piloti, solid.*, input.float_slider, math.lerp).
 * Glazing wires opacity 0.42-0.50 / roughness 0.08-0.12 through material.pbr
 * and mullions/frames get metalness 0.55-0.65 / roughness 0.28 brushed metal;
 * output.viewport preserves those PBR fields into the Three.js viewport.
 *
 * Loaded strictly via the Rhino File menu — no toolbar preset pills.
 */
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { bv, fv, iv, sv, vecPin } from "../../core/blueprint/catalog";

export type ShowcaseId =
  | "kinetic"
  | "unite"
  | "som"
  | "harbin"
  | "catenary_pavilion"
  | "multipipe_canopy"
  | "voronoi_pavilion"
  | "diagrid_tower"
  | "tensile_pavilion"
  | "commercial_cluster"
  | "commercial_floorplan"
  | "solar_courtyard"
  | "tower_core_plan"
  | "funicular_vault"
  | "concert_hall_acoustics"
  | "fifteen_min_district"
  | "kinetic_facade_tower"
  | "transit_concourse_crowd"
  | "tidal_hall"
  | "sky_terraces";

/* ------------------------------------------------------------------ */
/* Tiny graph builder so the four demos stay terse and wire-safe      */
/* ------------------------------------------------------------------ */

interface Builder {
  nodes: NodeInstance[];
  wires: Wire[];
  node: (
    id: string,
    kind: string,
    x: number,
    label: string | null,
    params?: Record<string, PinValue>,
  ) => string;
  wire: (fromNode: string, fromPin: string, toNode: string, toPin: string) => void;
  /** event.on_build exec -> sequence, then chain every viewport in order. */
  execChain: (viewportIds: string[]) => void;
}

function createBuilder(): Builder {
  const nodes: NodeInstance[] = [];
  const wires: Wire[] = [];
  let wireSeq = 0;
  const node: Builder["node"] = (id, kind, x, label, params = {}) => {
    nodes.push({ id, kind, position: [x, 120 + nodes.length * 150], label, params });
    return id;
  };
  const wire: Builder["wire"] = (fromNode, fromPin, toNode, toPin) => {
    wireSeq += 1;
    wires.push({ id: `w${wireSeq}`, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin });
  };
  const execChain: Builder["execChain"] = (viewportIds) => {
    node("event", "event.on_build", 0, null);
    node("sequence", "flow.sequence", 300, null);
    wire("event", "exec", "sequence", "exec");
    viewportIds.forEach((vp, i) => {
      if (i === 0) wire("sequence", "then_0", vp, "exec");
      else wire(viewportIds[i - 1] as string, "exec", vp, "exec");
    });
  };
  return { nodes, wires, node, wire, execChain };
}

function toGraph(name: string, description: string, b: Builder): BlueprintGraph {
  return { version: "1.0", name, description, nodes: b.nodes, wires: b.wires };
}

/** output.viewport node (colour pins are Int, per catalog). */
function viewport(
  b: Builder,
  id: string,
  x: number,
  label: string,
  name: string,
  layer: string,
  r: number,
  g: number,
  bl: number,
): string {
  return b.node(id, "output.viewport", x, label, {
    name: sv(name),
    layer: sv(layer),
    r: iv(r),
    g: iv(g),
    b: iv(bl),
  });
}

/** transform.set_color node chained after `src`. Returns the colour node id. */
function coloured(
  b: Builder,
  id: string,
  x: number,
  src: string,
  srcPin: string,
  r: number,
  g: number,
  bl: number,
  name: string,
): string {
  b.node(id, "transform.set_color", x, null, {
    r: fv(r),
    g: fv(g),
    b: fv(bl),
    name: sv(name),
  });
  b.wire(src, srcPin, id, "geometry");
  return id;
}

/**
 * material.pbr node chained after `src`. Colour is left untouched
 * (r=g=b=-1, per catalog: colour only applies when all >= 0), so chain it
 * after `coloured(...)`; PBR fields survive list.array_2d and
 * output.viewport. Returns the pbr node id — wire THAT onward.
 */
function pbr(
  b: Builder,
  id: string,
  x: number,
  src: string,
  srcPin: string,
  opacity: number,
  roughness: number,
  metalness: number,
  name: string,
): string {
  b.node(id, "material.pbr", x, null, {
    r: fv(-1),
    g: fv(-1),
    b: fv(-1),
    opacity: fv(opacity),
    roughness: fv(roughness),
    metalness: fv(metalness),
    name: sv(name),
  });
  b.wire(src, srcPin, id, "geometry");
  return id;
}

/* ===================================================================== */
/* 1. Kinetic breathing louver stadium                                   */
/* ===================================================================== */

function kineticGraph(): BlueprintGraph {
  const b = createBuilder();

  // kinetic_t slider 0..1 (default 0.35) -> lerp(12, 82, kinetic_t) degrees.
  b.node("kinetic_t", "input.float_slider", 300, "kinetic_t", {
    value: fv(0.35),
    min: fv(0),
    max: fv(1),
  });
  b.node("open_angle", "math.lerp", 600, "OpenAngle", { a: fv(12), b: fv(82), t: fv(0.35) });
  b.wire("kinetic_t", "value", "open_angle", "t");

  // Curved ring of kinetic shading louvers (parametric cylinder ring).
  b.node("louvers", "panel.louvers", 900, null, {
    u_divs: iv(36),
    v_divs: iv(6),
    blade_d: fv(0.9),
    blade_t: fv(0.06),
    along_u: bv(true),
    radius: fv(18),
    height: fv(12),
    center: vecPin(0, 0, 0),
  });
  b.wire("open_angle", "result", "louvers", "open_angle_deg");
  const louversCol = coloured(b, "louvers_color", 1200, "louvers", "geometry", 196, 158, 92, "KineticLouvers");
  // Champagne metallic veil: brushed metal, fully opaque.
  const louversPbr = pbr(b, "louvers_pbr", 1350, louversCol, "geometry", 1, 0.28, 0.55, "KineticLouvers");

  // Retractable skylight canopy cone + glass drum + concrete core + deck.
  b.node("canopy", "solid.cone", 900, null, {
    radius: fv(19),
    height: fv(3),
    segments: iv(36),
    base: vecPin(0, 0, 11),
  });
  const canopyCol = coloured(b, "canopy_color", 1200, "canopy", "geometry", 232, 230, 222, "SkylightCanopy");
  // Retractable oculus roof: translucent so the pitch shows through when closed.
  const canopyPbr = pbr(b, "canopy_pbr", 1350, canopyCol, "geometry", 0.5, 0.1, 0.1, "SkylightCanopy");
  b.node("glass_drum", "solid.cylinder", 900, null, {
    radius: fv(16),
    height: fv(10.5),
    segments: iv(36),
    base: vecPin(0, 0, 0.3),
  });
  const glassCol = coloured(b, "glass_color", 1200, "glass_drum", "geometry", 96, 154, 172, "GlassDrum");
  // Sky-blue glass drum: real translucent PBR glass over the stadium core.
  const glassPbr = pbr(b, "glass_pbr", 1350, glassCol, "geometry", 0.48, 0.1, 0.08, "GlassDrum");
  b.node("core", "solid.cylinder", 900, null, {
    radius: fv(13),
    height: fv(11),
    segments: iv(36),
    base: vecPin(0, 0, 0.3),
  });
  const coreCol = coloured(b, "core_color", 1200, "core", "geometry", 186, 182, 172, "StadiumCore");
  b.node("deck", "solid.box", 900, null, {
    width: fv(46),
    depth: fv(46),
    height: fv(0.6),
    center: vecPin(0, 0, 0.3),
  });

  const vps: string[] = [];
  vps.push(viewport(b, "vp_deck", 1500, "PodiumDeck", "PodiumDeck", "Architecture", 158, 152, 140));
  b.wire("deck", "geometry", "vp_deck", "geometry");
  vps.push(viewport(b, "vp_core", 1500, "StadiumCore", "StadiumCore", "Architecture", 186, 182, 172));
  b.wire(coreCol, "geometry", "vp_core", "geometry");
  vps.push(viewport(b, "vp_glass", 1500, "GlassDrum", "GlassDrum", "Glazing", 96, 154, 172));
  b.wire(glassPbr, "geometry", "vp_glass", "geometry");
  vps.push(viewport(b, "vp_canopy", 1500, "SkylightCanopy", "SkylightCanopy", "Roof", 232, 230, 222));
  b.wire(canopyPbr, "geometry", "vp_canopy", "geometry");
  vps.push(viewport(b, "vp_louvers", 1500, "KineticLouvers", "KineticLouvers", "Facade", 196, 158, 92));
  b.wire(louversPbr, "geometry", "vp_louvers", "geometry");

  b.execChain(vps);
  return toGraph(
    "showcase_kinetic_stadium",
    "Kinetic Breathing Louver Pavilion / Stadium Facade — kinetic_t (0..1) lerps louver angle 12..82deg. Hit Play in the Kinetic Timeline.",
    b,
  );
}

/* ===================================================================== */
/* 2. Modernist modular housing slab (Unite style)                       */
/* ===================================================================== */

function uniteGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];

  // Ground + tapered pilotis grid (6 x 2) lifting the slab.
  b.node("ground", "solid.box", 600, null, {
    width: fv(30),
    depth: fv(16),
    height: fv(0.3),
    center: vecPin(9, 3, -0.15),
  });
  vps.push(viewport(b, "vp_ground", 1800, "Ground", "Ground", "Site", 150, 148, 138));
  b.wire("ground", "geometry", "vp_ground", "geometry");

  b.node("piloti", "arch.tapered_piloti", 600, null, {
    bottom_w: fv(0.9),
    bottom_d: fv(1.2),
    top_w: fv(1.6),
    top_d: fv(2.2),
    height: fv(7),
    origin: vecPin(0, 0, 0),
  });
  const pilotiCol = coloured(b, "piloti_color", 900, "piloti", "geometry", 185, 178, 165, "Pilotis");
  b.node("piloti_array", "list.array_2d", 1200, null, {
    count_x: iv(6),
    count_y: iv(2),
    step_x: fv(3.6),
    step_y: fv(6),
    step_z: fv(0),
    merge: bv(true),
  });
  b.wire(pilotiCol, "geometry", "piloti_array", "geometry");
  vps.push(viewport(b, "vp_piloti", 1800, "Pilotis", "Pilotis", "Structure", 185, 178, 165));
  b.wire("piloti_array", "geometry", "vp_piloti", "geometry");

  // Transfer deck, slab core and roof slab.
  b.node("deck", "solid.box", 600, null, {
    width: fv(23),
    depth: fv(8.5),
    height: fv(0.45),
    center: vecPin(9, 3, 7.225),
  });
  vps.push(viewport(b, "vp_deck", 1800, "TransferDeck", "TransferDeck", "Structure", 178, 172, 160));
  b.wire("deck", "geometry", "vp_deck", "geometry");

  b.node("core", "solid.box", 600, null, {
    width: fv(21.6),
    depth: fv(5.5),
    height: fv(12.8),
    center: vecPin(9, 3, 13.85),
  });
  vps.push(viewport(b, "vp_core", 1800, "SlabCore", "SlabCore", "Architecture", 205, 200, 188));
  b.wire("core", "geometry", "vp_core", "geometry");

  b.node("roof_slab", "solid.box", 600, null, {
    width: fv(23),
    depth: fv(8.5),
    height: fv(0.45),
    center: vecPin(9, 3, 20.475),
  });
  vps.push(viewport(b, "vp_roof", 1800, "RoofSlab", "RoofSlab", "Structure", 178, 172, 160));
  b.wire("roof_slab", "geometry", "vp_roof", "geometry");

  // Polychrome balcony bays: one coloured box_frame column per bay, arrayed
  // over 4 floors (list.array_2d stacks via step_z).
  const bays = [
    { label: "Red", r: 202, g: 62, bl: 46 },
    { label: "Yellow", r: 236, g: 182, bl: 42 },
    { label: "Blue", r: 48, g: 92, bl: 192 },
    { label: "ConcreteA", r: 190, g: 184, bl: 172 },
    { label: "ConcreteB", r: 190, g: 184, bl: 172 },
    { label: "ConcreteC", r: 190, g: 184, bl: 172 },
  ];
  bays.forEach((bay, i) => {
    const bayId = `bay_${bay.label}`;
    b.node(bayId, "arch.box_frame", 600, null, {
      width: fv(3.6),
      depth: fv(2),
      height: fv(3),
      wall_t: fv(0.25),
      slab_t: fv(0.25),
      back_wall: bv(true),
      origin: vecPin(1.8 + i * 3.6, 0, 7.45),
    });
    const colId = coloured(b, `${bayId}_color`, 900, bayId, "geometry", bay.r, bay.g, bay.bl, `Balcony${bay.label}`);
    b.node(`${bayId}_array`, "list.array_2d", 1200, null, {
      count_x: iv(1),
      count_y: iv(4),
      step_x: fv(0),
      step_y: fv(0),
      step_z: fv(3.2),
      merge: bv(true),
    });
    b.wire(colId, "geometry", `${bayId}_array`, "geometry");
    const vpId = `vp_${bayId}`;
    vps.push(viewport(b, vpId, 1800, `Balcony${bay.label}`, `Balcony${bay.label}`, "Facade", bay.r, bay.g, bay.bl));
    b.wire(`${bayId}_array`, "geometry", vpId, "geometry");
  });

  // Glazed mid-street behind the balconies: bronze window bays + recessed glass.
  b.node("win_bay", "arch.window_bay", 600, null, {
    width: fv(3),
    height: fv(2.8),
    recess_depth: fv(0.55),
    frame_w: fv(0.12),
    cols: iv(3),
    rows: iv(2),
    mullion_w: fv(0.06),
    origin: vecPin(1.8, -1.05, 7.6),
  });
  const frameCol = coloured(b, "win_frame_color", 900, "win_bay", "frame", 92, 78, 58, "WindowFrames");
  const glassCol = coloured(b, "win_glass_color", 900, "win_bay", "glass", 84, 148, 168, "WindowGlass");
  // Bronze window frames: brushed metal. Glazed mid-street: translucent glass.
  const framePbr = pbr(b, "win_frame_pbr", 1050, frameCol, "geometry", 1, 0.28, 0.65, "WindowFrames");
  const glassPbr = pbr(b, "win_glass_pbr", 1050, glassCol, "geometry", 0.46, 0.1, 0.05, "WindowGlass");
  const winArray = (id: string, src: string): string => {
    b.node(id, "list.array_2d", 1200, null, {
      count_x: iv(6),
      count_y: iv(4),
      step_x: fv(3.6),
      step_y: fv(0),
      step_z: fv(3.2),
      merge: bv(true),
    });
    b.wire(src, "geometry", id, "geometry");
    return id;
  };
  const frameArray = winArray("win_frame_array", framePbr);
  const glassArray = winArray("win_glass_array", glassPbr);
  vps.push(viewport(b, "vp_win_frame", 1800, "WindowFrames", "WindowFrames", "Facade", 92, 78, 58));
  b.wire(frameArray, "geometry", "vp_win_frame", "geometry");
  vps.push(viewport(b, "vp_win_glass", 1800, "WindowGlass", "WindowGlass", "Glazing", 84, 148, 168));
  b.wire(glassArray, "geometry", "vp_win_glass", "geometry");

  // Rooftop pavilion + its roof.
  b.node("pavilion", "arch.box_frame", 600, null, {
    width: fv(7.2),
    depth: fv(5),
    height: fv(3),
    wall_t: fv(0.3),
    slab_t: fv(0.3),
    back_wall: bv(true),
    origin: vecPin(9, 3, 20.7),
  });
  const pavCol = coloured(b, "pavilion_color", 900, "pavilion", "geometry", 214, 208, 196, "RoofPavilion");
  vps.push(viewport(b, "vp_pavilion", 1800, "RoofPavilion", "RoofPavilion", "Architecture", 214, 208, 196));
  b.wire(pavCol, "geometry", "vp_pavilion", "geometry");

  b.node("pavilion_roof", "solid.box", 600, null, {
    width: fv(8),
    depth: fv(5.8),
    height: fv(0.35),
    center: vecPin(9, 3, 23.875),
  });
  vps.push(viewport(b, "vp_pavilion_roof", 1800, "PavilionRoof", "PavilionRoof", "Roof", 160, 156, 146));
  b.wire("pavilion_roof", "geometry", "vp_pavilion_roof", "geometry");

  b.execChain(vps);
  return toGraph(
    "showcase_unite_slab",
    "Modernist Modular Housing Slab (Unite style) — tapered pilotis, transfer deck, polychrome box-frame balconies, glazed mid-street and rooftop pavilion.",
    b,
  );
}

/* ===================================================================== */
/* 3. Fluted black terracotta office tower (SOM 28&7 style)              */
/* ===================================================================== */

function somGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];

  b.node("ground", "solid.box", 600, null, {
    width: fv(24),
    depth: fv(14),
    height: fv(0.3),
    center: vecPin(7.5, 2, -0.15),
  });
  vps.push(viewport(b, "vp_ground", 2100, "Ground", "Ground", "Site", 140, 140, 135));
  b.wire("ground", "geometry", "vp_ground", "geometry");

  // Dark glazed core behind the pier/window facade grid.
  b.node("core", "solid.box", 600, null, {
    width: fv(15),
    depth: fv(6.5),
    height: fv(38),
    center: vecPin(7.5, 3.25, 19),
  });
  const coreCol = coloured(b, "core_color", 900, "core", "geometry", 52, 62, 72, "TowerCore");
  vps.push(viewport(b, "vp_core", 2100, "TowerCore", "TowerCore", "Glazing", 52, 62, 72));
  b.wire(coreCol, "geometry", "vp_core", "geometry");

  // Obsidian fluted piers: front grid (6 bays x 10 floors) + rear grid.
  const pierArray = (prefix: string, origin: [number, number, number]): void => {
    b.node(`${prefix}_pier`, "arch.fluted_pier", 600, null, {
      width: fv(0.85),
      depth: fv(0.65),
      height: fv(3.8),
      flute_depth: fv(0.22),
      segments: iv(12),
      origin: vecPin(origin[0], origin[1], origin[2]),
    });
    const col = coloured(b, `${prefix}_pier_color`, 900, `${prefix}_pier`, "geometry", 38, 34, 32, "FlutedPiers");
    // Fluted black terracotta: subtle glazed-ceramic sheen, fully opaque.
    const pierPbr = pbr(b, `${prefix}_pier_pbr`, 1050, col, "geometry", 1, 0.25, 0.1, "FlutedPiers");
    b.node(`${prefix}_array`, "list.array_2d", 1200, null, {
      count_x: iv(6),
      count_y: iv(10),
      step_x: fv(3),
      step_y: fv(0),
      step_z: fv(3.8),
      merge: bv(true),
    });
    b.wire(pierPbr, "geometry", `${prefix}_array`, "geometry");
    const vpId = `vp_${prefix}_piers`;
    vps.push(viewport(b, vpId, 2100, prefix === "front" ? "FlutedPiersFront" : "FlutedPiersRear", `FlutedPiers${prefix}`, "Facade", 38, 34, 32));
    b.wire(`${prefix}_array`, "geometry", vpId, "geometry");
  };
  pierArray("front", [0, 0, 0]);
  pierArray("rear", [0, 6.5, 0]);

  // Recessed bronze-mullion window bays between the front piers.
  b.node("win_bay", "arch.window_bay", 600, null, {
    width: fv(2.1),
    height: fv(3.3),
    recess_depth: fv(0.45),
    frame_w: fv(0.12),
    cols: iv(3),
    rows: iv(2),
    mullion_w: fv(0.06),
    origin: vecPin(1.5, -0.35, 0.2),
  });
  const frameCol = coloured(b, "win_frame_color", 900, "win_bay", "frame", 124, 98, 62, "BronzeFrames");
  const glassCol = coloured(b, "win_glass_color", 900, "win_bay", "glass", 64, 98, 118, "TowerGlass");
  // Bronze mullions: brushed metal. Recessed bays: translucent low-E glass.
  const framePbr = pbr(b, "win_frame_pbr", 1050, frameCol, "geometry", 1, 0.28, 0.65, "BronzeFrames");
  const glassPbr = pbr(b, "win_glass_pbr", 1050, glassCol, "geometry", 0.44, 0.08, 0.12, "TowerGlass");
  const winArray = (id: string, src: string): string => {
    b.node(id, "list.array_2d", 1200, null, {
      count_x: iv(5),
      count_y: iv(10),
      step_x: fv(3),
      step_y: fv(0),
      step_z: fv(3.8),
      merge: bv(true),
    });
    b.wire(src, "geometry", id, "geometry");
    return id;
  };
  const frameArray = winArray("win_frame_array", framePbr);
  const glassArray = winArray("win_glass_array", glassPbr);
  vps.push(viewport(b, "vp_win_frame", 2100, "BronzeFrames", "BronzeFrames", "Facade", 124, 98, 62));
  b.wire(frameArray, "geometry", "vp_win_frame", "geometry");
  vps.push(viewport(b, "vp_win_glass", 2100, "TowerGlass", "TowerGlass", "Glazing", 64, 98, 118));
  b.wire(glassArray, "geometry", "vp_win_glass", "geometry");

  // Double-height lobby glazing + entrance canopy.
  b.node("lobby_bay", "arch.window_bay", 600, null, {
    width: fv(13.5),
    height: fv(7.2),
    recess_depth: fv(0.8),
    frame_w: fv(0.18),
    cols: iv(6),
    rows: iv(2),
    mullion_w: fv(0.1),
    origin: vecPin(7.5, -0.45, 0),
  });
  const lobbyFrameCol = coloured(b, "lobby_frame_color", 900, "lobby_bay", "frame", 124, 98, 62, "LobbyFrames");
  const lobbyGlassCol = coloured(b, "lobby_glass_color", 900, "lobby_bay", "glass", 84, 124, 140, "LobbyGlass");
  const lobbyFramePbr = pbr(b, "lobby_frame_pbr", 1050, lobbyFrameCol, "geometry", 1, 0.28, 0.65, "LobbyFrames");
  const lobbyGlassPbr = pbr(b, "lobby_glass_pbr", 1050, lobbyGlassCol, "geometry", 0.44, 0.08, 0.12, "LobbyGlass");
  vps.push(viewport(b, "vp_lobby_frame", 2100, "LobbyFrames", "LobbyFrames", "Facade", 124, 98, 62));
  b.wire(lobbyFramePbr, "geometry", "vp_lobby_frame", "geometry");
  vps.push(viewport(b, "vp_lobby_glass", 2100, "LobbyGlass", "LobbyGlass", "Glazing", 84, 124, 140));
  b.wire(lobbyGlassPbr, "geometry", "vp_lobby_glass", "geometry");

  b.node("canopy", "solid.box", 600, null, {
    width: fv(16),
    depth: fv(3.5),
    height: fv(0.35),
    center: vecPin(7.5, -2.2, 3.9),
  });
  const canopyCol = coloured(b, "canopy_color", 900, "canopy", "geometry", 62, 56, 50, "LobbyCanopy");
  const canopyPbr = pbr(b, "canopy_pbr", 1050, canopyCol, "geometry", 1, 0.28, 0.55, "LobbyCanopy");
  vps.push(viewport(b, "vp_canopy", 2100, "LobbyCanopy", "LobbyCanopy", "Structure", 62, 56, 50));
  b.wire(canopyPbr, "geometry", "vp_canopy", "geometry");

  // Setback glazed penthouse crowning the 10-story grid.
  b.node("penthouse", "arch.box_frame", 600, null, {
    width: fv(9),
    depth: fv(5.5),
    height: fv(3.4),
    wall_t: fv(0.25),
    slab_t: fv(0.3),
    back_wall: bv(true),
    origin: vecPin(7.5, 3.25, 38),
  });
  const pentCol = coloured(b, "penthouse_color", 900, "penthouse", "geometry", 48, 42, 40, "Penthouse");
  vps.push(viewport(b, "vp_penthouse", 2100, "Penthouse", "Penthouse", "Architecture", 48, 42, 40));
  b.wire(pentCol, "geometry", "vp_penthouse", "geometry");

  b.node("pent_glass_bay", "arch.window_bay", 600, null, {
    width: fv(8),
    height: fv(2.8),
    recess_depth: fv(0.5),
    frame_w: fv(0.12),
    cols: iv(4),
    rows: iv(1),
    mullion_w: fv(0.06),
    origin: vecPin(7.5, 0.6, 38.3),
  });
  const pentFrameCol = coloured(b, "pent_frame_color", 900, "pent_glass_bay", "frame", 124, 98, 62, "PenthouseFrames");
  const pentGlassCol = coloured(b, "pent_glass_color", 900, "pent_glass_bay", "glass", 92, 130, 148, "PenthouseGlass");
  // Rooftop terrace glazing: metallic mullions + translucent low-E glass.
  const pentFramePbr = pbr(b, "pent_frame_pbr", 1050, pentFrameCol, "geometry", 1, 0.28, 0.65, "PenthouseFrames");
  const pentGlassPbr = pbr(b, "pent_glass_pbr", 1050, pentGlassCol, "geometry", 0.44, 0.08, 0.12, "PenthouseGlass");
  vps.push(viewport(b, "vp_pent_frame", 2100, "PenthouseFrames", "PenthouseFrames", "Facade", 124, 98, 62));
  b.wire(pentFramePbr, "geometry", "vp_pent_frame", "geometry");
  vps.push(viewport(b, "vp_pent_glass", 2100, "PenthouseGlass", "PenthouseGlass", "Glazing", 92, 130, 148));
  b.wire(pentGlassPbr, "geometry", "vp_pent_glass", "geometry");

  b.node("pent_roof", "solid.box", 600, null, {
    width: fv(9.6),
    depth: fv(6),
    height: fv(0.35),
    center: vecPin(7.5, 3.25, 41.575),
  });
  vps.push(viewport(b, "vp_pent_roof", 2100, "PenthouseRoof", "PenthouseRoof", "Roof", 62, 56, 50));
  b.wire("pent_roof", "geometry", "vp_pent_roof", "geometry");

  b.execChain(vps);
  return toGraph(
    "showcase_som_tower",
    "Fluted Black Terracotta Office Tower (SOM 28&7 style) — 10-story obsidian fluted-pier grid, recessed bronze window bays, double-height lobby canopy and setback penthouse.",
    b,
  );
}

/* ===================================================================== */
/* 4. Harbin Opera House: snow ribbon shells + glass diagrid dome        */
/* ===================================================================== */

function harbinGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 1800, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Terraced grand plaza: three stacked stone slabs (tops at z 0.5 / 1.0 / 1.5).
  const terraces = [
    { id: "terrace_low", label: "PlazaTerraceLow", width: 68, depth: 44, cz: 0.25, r: 158, g: 150, bl: 136 },
    { id: "terrace_mid", label: "PlazaTerraceMid", width: 62, depth: 39, cz: 0.75, r: 168, g: 160, bl: 146 },
    { id: "terrace_top", label: "PlazaTerraceTop", width: 56, depth: 34, cz: 1.25, r: 178, g: 170, bl: 156 },
  ];
  terraces.forEach((terrace) => {
    b.node(terrace.id, "solid.box", 600, null, {
      width: fv(terrace.width),
      depth: fv(terrace.depth),
      height: fv(0.5),
      center: vecPin(0, 0, terrace.cz),
    });
    addViewport(`vp_${terrace.id}`, terrace.label, "Site", terrace.r, terrace.g, terrace.bl, terrace.id);
  });

  // Glossy ice-blue reflecting pools on the front ledge + Songhua River strip.
  const pool = (id: string, label: string, width: number, depth: number, cx: number, cy: number, cz: number): void => {
    b.node(id, "solid.box", 600, null, {
      width: fv(width),
      depth: fv(depth),
      height: fv(0.22),
      center: vecPin(cx, cy, cz),
    });
    const col = coloured(b, `${id}_color`, 900, id, "geometry", 104, 182, 212, label);
    const poolPbr = pbr(b, `${id}_pbr`, 1050, col, "geometry", 0.84, 0.06, 0.05, label);
    addViewport(`vp_${id}`, label, "Water", 104, 182, 212, poolPbr);
  };
  pool("pool_left", "ReflectingPoolLeft", 20, 2.2, -16, -18.2, 1.11);
  pool("pool_right", "ReflectingPoolRight", 20, 2.2, 16, -18.2, 1.11);
  pool("river", "SonghuaRiver", 76, 7, 0, -27, 0.11);

  // Low theatre bases grounding each ribbon shell on the top terrace.
  const theatreBase = (id: string, label: string, cx: number, width: number): void => {
    b.node(id, "solid.box", 600, null, {
      width: fv(width),
      depth: fv(19),
      height: fv(2),
      center: vecPin(cx, -0.5, 2.5),
    });
    addViewport(`vp_${id}`, label, "Architecture", 176, 168, 154, id);
  };
  theatreBase("main_base", "MainTheatreBase", -17, 15);
  theatreBase("small_base", "SmallTheatreBase", 17.5, 14);

  // TWO sweeping snow-white ribbon shells: organic parabolic arch sections
  // (curve.nurbs_points over points on z = 1.5 + h*(1 - t^2)) lofted
  // front-to-back with solid.loft_sections, crests drifting toward the dome.
  // Main shell apex ~28 m on the left; small shell apex ~18 m on the right.
  const archSection = (id: string, cx: number, y: number, halfWidth: number, height: number): void => {
    const ctrl: string[] = [];
    for (let i = 0; i <= 6; i += 1) {
      const t = -1 + i / 3;
      const x = cx + t * halfWidth;
      const z = 1.5 + height * Math.max(0, 1 - t * t);
      ctrl.push(`[${x.toFixed(2)},${y.toFixed(2)},${z.toFixed(2)}]`);
    }
    b.node(id, "curve.nurbs_points", 600, null, {
      points_json: sv(`[${ctrl.join(",")}]`),
      closed: bv(false),
      samples: iv(21),
    });
  };
  const ribbonShell = (
    prefix: string,
    name: string,
    sections: ReadonlyArray<readonly [number, number, number, number]>,
  ): void => {
    const pins = ["a", "b", "c", "d"] as const;
    sections.forEach((section, i) => {
      archSection(`${prefix}_sec_${pins[i]}`, section[0], section[1], section[2], section[3]);
    });
    b.node(`${prefix}_loft`, "solid.loft_sections", 900, null, { cap: bv(true) });
    sections.forEach((_, i) => {
      b.wire(`${prefix}_sec_${pins[i]}`, "curve", `${prefix}_loft`, pins[i] as string);
    });
    const col = coloured(b, `${prefix}_color`, 1200, `${prefix}_loft`, "geometry", 242, 245, 248, name);
    const shellPbr = pbr(b, `${prefix}_pbr`, 1350, col, "geometry", 1, 0.35, 0.22, name);
    addViewport(`vp_${prefix}`, name, "Roof", 242, 245, 248, shellPbr);
  };
  ribbonShell("main_shell", "MainSnowShell", [
    [-19, -13, 8.5, 8],
    [-17.5, -5, 10, 22],
    [-17, 3, 10.5, 26.5],
    [-18.5, 11, 9, 13],
  ]);
  ribbonShell("small_shell", "SmallSnowShell", [
    [18.5, -11, 7.5, 5],
    [17.5, -3, 9, 14],
    [17, 5, 9.5, 16.5],
    [18.5, 12, 8, 8.5],
  ]);

  // Warm Manchurian ash wood auditorium core glowing through the dome glass:
  // a low drum under a sculpted ellipsoid hall (188, 122, 62).
  b.node("aud_drum", "solid.cylinder", 600, null, {
    radius: fv(7.5),
    height: fv(4.5),
    segments: iv(36),
    base: vecPin(0, 1, 1.5),
  });
  const drumCol = coloured(b, "aud_drum_color", 900, "aud_drum", "geometry", 188, 122, 62, "AuditoriumDrum");
  const drumPbr = pbr(b, "aud_drum_pbr", 1050, drumCol, "geometry", 1, 0.55, 0.05, "AuditoriumDrum");
  addViewport("vp_aud_drum", "AuditoriumDrum", "Architecture", 188, 122, 62, drumPbr);

  b.node("aud_core", "solid.sphere", 600, null, {
    radius: fv(8),
    segments: iv(36),
    center: vecPin(0, 1, 5),
  });
  b.node("aud_core_scale", "transform.scale_xyz", 750, null, {
    sx: fv(1.3),
    sy: fv(1.05),
    sz: fv(0.72),
    center: vecPin(0, 1, 5),
  });
  b.wire("aud_core", "geometry", "aud_core_scale", "geometry");
  const coreCol = coloured(b, "aud_core_color", 900, "aud_core_scale", "geometry", 188, 122, 62, "AuditoriumCore");
  const corePbr = pbr(b, "aud_core_pbr", 1050, coreCol, "geometry", 1, 0.55, 0.05, "AuditoriumCore");
  addViewport("vp_aud_core", "AuditoriumCore", "Architecture", 188, 122, 62, corePbr);

  // Crystalline sky-blue glass diagrid dome nestled between the shells:
  // squashed sphere, opacity 0.40 so the warm core glows visibly through it.
  b.node("dome", "solid.sphere", 600, null, {
    radius: fv(11.5),
    segments: iv(36),
    center: vecPin(0, 1, 5.2),
  });
  b.node("dome_scale", "transform.scale_xyz", 750, null, {
    sx: fv(1),
    sy: fv(0.92),
    sz: fv(0.78),
    center: vecPin(0, 1, 5.2),
  });
  b.wire("dome", "geometry", "dome_scale", "geometry");
  const domeCol = coloured(b, "dome_color", 900, "dome_scale", "geometry", 120, 186, 214, "OperaDomeGlass");
  const domePbr = pbr(b, "dome_pbr", 1050, domeCol, "geometry", 0.40, 0.08, 0.08, "OperaDomeGlass");
  addViewport("vp_dome", "OperaDomeGlass", "Glazing", 120, 186, 214, domePbr);

  // Brushed-silver diagrid: louver drum hugging the dome + equator ring.
  b.node("diagrid", "panel.louvers", 600, null, {
    u_divs: iv(36),
    v_divs: iv(6),
    blade_d: fv(0.45),
    blade_t: fv(0.08),
    along_u: bv(true),
    radius: fv(12.1),
    height: fv(8),
    center: vecPin(0, 1, 1.5),
    open_angle_deg: fv(45),
  });
  const diagridCol = coloured(b, "diagrid_color", 900, "diagrid", "geometry", 168, 182, 194, "DiagridFrames");
  const diagridPbr = pbr(b, "diagrid_pbr", 1050, diagridCol, "geometry", 1, 0.32, 0.72, "DiagridFrames");
  addViewport("vp_diagrid", "DiagridFrames", "Facade", 168, 182, 194, diagridPbr);

  b.node("dome_ring", "solid.torus", 600, null, {
    major_radius: fv(11.6),
    minor_radius: fv(0.18),
    u_segments: iv(48),
    v_segments: iv(10),
    center: vecPin(0, 1, 5.2),
  });
  b.node("dome_ring_scale", "transform.scale_xyz", 750, null, {
    sx: fv(1),
    sy: fv(0.92),
    sz: fv(1),
    center: vecPin(0, 1, 5.2),
  });
  b.wire("dome_ring", "geometry", "dome_ring_scale", "geometry");
  const ringCol = coloured(b, "dome_ring_color", 900, "dome_ring_scale", "geometry", 168, 182, 194, "DomeRing");
  const ringPbr = pbr(b, "dome_ring_pbr", 1050, ringCol, "geometry", 1, 0.32, 0.72, "DomeRing");
  addViewport("vp_dome_ring", "DomeRing", "Facade", 168, 182, 194, ringPbr);

  // Glazed entrance pavilion between the shells, in front of the dome.
  b.node("entrance", "solid.box", 600, null, {
    width: fv(12),
    depth: fv(3),
    height: fv(4),
    center: vecPin(0, -12.5, 3.5),
  });
  const entranceCol = coloured(b, "entrance_color", 900, "entrance", "geometry", 110, 176, 204, "OperaEntranceGlass");
  const entrancePbr = pbr(b, "entrance_pbr", 1050, entranceCol, "geometry", 0.40, 0.08, 0.08, "OperaEntranceGlass");
  addViewport("vp_entrance", "OperaEntranceGlass", "Glazing", 110, 176, 204, entrancePbr);

  b.execChain(vps);
  return toGraph(
    "showcase_harbin_opera",
    "Harbin Opera House — two sweeping snow-white ribbon shells (242,245,248; roughness 0.35, metalness 0.22) flanking a translucent sky-blue glass diagrid dome (opacity 0.40) over a warm Manchurian ash wood core (188,122,62), terraced plaza steps and glossy reflecting pools.",
    b,
  );
}

/* ===================================================================== */
/* 5. V9 Catenary Pavilion: suspension cable net over a glass core       */
/* ===================================================================== */

function catenaryPavilionGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2100, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Podium deck the cable net floats over.
  b.node("deck", "solid.box", 600, null, {
    width: fv(30),
    depth: fv(20),
    height: fv(0.5),
    center: vecPin(0, 0, 0.25),
  });
  addViewport("vp_deck", "PavilionDeck", "Site", 156, 150, 138, "deck");

  // Glass pavilion core wrapped in a tight Rhino 8 ShrinkWrap skin (V9).
  b.node("core", "solid.box", 600, null, {
    width: fv(12),
    depth: fv(7),
    height: fv(3.2),
    center: vecPin(0, 0, 2.1),
  });
  b.node("core_wrap", "solid.shrink_wrap", 900, null, {
    edge_length: fv(0.65),
    offset: fv(0.12),
  });
  b.wire("core", "geometry", "core_wrap", "geometry");
  const coreCol = coloured(b, "core_wrap_color", 1200, "core_wrap", "geometry", 150, 196, 214, "WrappedGlassCore");
  const corePbr = pbr(b, "core_wrap_pbr", 1350, coreCol, "geometry", 0.55, 0.12, 0.1, "WrappedGlassCore");
  addViewport("vp_core_wrap", "WrappedGlassCore", "Glazing", 150, 196, 214, corePbr);

  // Corner pylons + two beefier main masts carry the net at z = 12.
  const pylon = (id: string, x: number, y: number, radius: number, label: string): void => {
    b.node(id, "solid.cylinder", 600, null, {
      radius: fv(radius),
      height: fv(11.5),
      segments: iv(20),
      base: vecPin(x, y, 0.5),
    });
    const col = coloured(b, `${id}_color`, 900, id, "geometry", 142, 150, 160, label);
    const pbrId = pbr(b, `${id}_pbr`, 1050, col, "geometry", 1, 0.35, 0.65, label);
    addViewport(`vp_${id}`, label, "Structure", 142, 150, 160, pbrId);
  };
  pylon("mast_west", -11, 0, 0.38, "MainMastWest");
  pylon("mast_east", 11, 0, 0.38, "MainMastEast");
  pylon("pylon_sw", -11, -8, 0.24, "PylonSW");
  pylon("pylon_se", 11, -8, 0.24, "PylonSE");
  pylon("pylon_nw", -11, 8, 0.24, "PylonNW");
  pylon("pylon_ne", 11, 8, 0.24, "PylonNE");

  // Suspension net: V9 curve.catenary cables swept into steel ribbons.
  // Five cross-span cables (the y=0 main cable sags deepest) plus two
  // longitudinal side cables tying the pylon tops together.
  const cable = (
    id: string,
    label: string,
    from: [number, number, number],
    to: [number, number, number],
    sag: number,
    width: number,
  ): void => {
    b.node(id, "curve.catenary", 600, null, {
      from: vecPin(from[0], from[1], from[2]),
      to: vecPin(to[0], to[1], to[2]),
      sag: fv(sag),
      samples: iv(33),
    });
    b.node(`${id}_ribbon`, "solid.ribbon", 900, null, {
      width: fv(width),
      thickness: fv(0.07),
      up: vecPin(0, 0, 1),
      samples: iv(32),
    });
    b.wire(id, "curve", `${id}_ribbon`, "curve");
    const col = coloured(b, `${id}_color`, 1200, `${id}_ribbon`, "geometry", 168, 176, 188, label);
    const pbrId = pbr(b, `${id}_pbr`, 1350, col, "geometry", 1, 0.32, 0.7, label);
    addViewport(`vp_${id}`, label, "Structure", 168, 176, 188, pbrId);
  };
  cable("cable_s", "CatenaryCableSouth", [-11, -8, 12], [11, -8, 12], 3, 0.22);
  cable("cable_ms", "CatenaryCableMidSouth", [-11, -4, 12], [11, -4, 12], 3.6, 0.22);
  cable("cable_main", "CatenaryMainCable", [-11, 0, 12], [11, 0, 12], 4.5, 0.45);
  cable("cable_mn", "CatenaryCableMidNorth", [-11, 4, 12], [11, 4, 12], 3.6, 0.22);
  cable("cable_n", "CatenaryCableNorth", [-11, 8, 12], [11, 8, 12], 3, 0.22);
  cable("cable_west_side", "CatenarySideCableWest", [-11, -8, 12], [-11, 8, 12], 1.5, 0.2);
  cable("cable_east_side", "CatenarySideCableEast", [11, -8, 12], [11, 8, 12], 1.5, 0.2);

  // Warm lanterns hanging just below the main cable's sag curve.
  const lantern = (id: string, x: number, z: number): void => {
    b.node(id, "solid.sphere", 600, null, {
      radius: fv(0.38),
      segments: iv(20),
      center: vecPin(x, 0, z),
    });
    const col = coloured(b, `${id}_color`, 900, id, "geometry", 246, 198, 110, id === "lantern_c" ? "LanternCentre" : `Lantern${id.slice(-1)}`);
    const pbrId = pbr(b, `${id}_pbr`, 1050, col, "geometry", 0.85, 0.4, 0.05, "Lantern");
    addViewport(`vp_${id}`, `Lantern${id}`, "Lighting", 246, 198, 110, pbrId);
  };
  lantern("lantern_w", -6, 8.3);
  lantern("lantern_c", 0, 6.9);
  lantern("lantern_e", 6, 8.3);

  // Shallow reflecting pool in front of the wrapped core.
  b.node("pool", "solid.box", 600, null, {
    width: fv(16),
    depth: fv(2.4),
    height: fv(0.22),
    center: vecPin(0, -7.5, 0.61),
  });
  const poolCol = coloured(b, "pool_color", 900, "pool", "geometry", 104, 182, 212, "PavilionPool");
  const poolPbr = pbr(b, "pool_pbr", 1050, poolCol, "geometry", 0.84, 0.06, 0.05, "PavilionPool");
  addViewport("vp_pool", "PavilionPool", "Water", 104, 182, 212, poolPbr);

  b.execChain(vps);
  return toGraph(
    "showcase_v9_catenary_pavilion",
    "V9 Catenary Pavilion — a suspension net of V9 curve.catenary cables (solid.ribbon steel bands, main cable sag 4.5) hung between six pylons over a solid.shrink_wrap glass core, with lanterns under the main cable.",
    b,
  );
}

/* ===================================================================== */
/* 6. V9 SubD MultiPipe Canopy: stitched pipe lattice over a wrapped drum */
/* ===================================================================== */

function multipipeCanopyGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2100, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  b.node("deck", "solid.box", 600, null, {
    width: fv(32),
    depth: fv(22),
    height: fv(0.5),
    center: vecPin(0, 0, 0.25),
  });
  addViewport("vp_deck", "CanopyDeck", "Site", 156, 150, 138, "deck");

  // Central drum, skinned with a V9 solid.shrink_wrap voxel wrap.
  b.node("drum", "solid.box", 600, null, {
    width: fv(7),
    depth: fv(4.5),
    height: fv(3),
    center: vecPin(0, 0, 2),
  });
  b.node("drum_wrap", "solid.shrink_wrap", 900, null, {
    edge_length: fv(0.6),
    offset: fv(0.15),
  });
  b.wire("drum", "geometry", "drum_wrap", "geometry");
  const drumCol = coloured(b, "drum_wrap_color", 1200, "drum_wrap", "geometry", 196, 188, 172, "WrappedDrum");
  const drumPbr = pbr(b, "drum_wrap_pbr", 1350, drumCol, "geometry", 1, 0.45, 0.08, "WrappedDrum");
  addViewport("vp_drum_wrap", "WrappedDrum", "Architecture", 196, 188, 172, drumPbr);

  // Four canopy columns whose tops (z = 9.5) anchor the pipe lattice.
  const column = (id: string, x: number, y: number): void => {
    b.node(id, "solid.cylinder", 600, null, {
      radius: fv(0.3),
      height: fv(9),
      segments: iv(20),
      base: vecPin(x, y, 0.5),
    });
    const col = coloured(b, `${id}_color`, 900, id, "geometry", 150, 156, 164, `Column${id.slice(-1).toUpperCase()}`);
    const pbrId = pbr(b, `${id}_pbr`, 1050, col, "geometry", 1, 0.35, 0.65, "CanopyColumn");
    addViewport(`vp_${id}`, `CanopyColumn${id}`, "Structure", 150, 156, 164, pbrId);
  };
  column("col_sw", -9, -6);
  column("col_se", 9, -6);
  column("col_nw", -9, 6);
  column("col_ne", 9, 6);

  // Lattice rails: four arched cross rails (V9 curve.catenary, X span) and
  // two longitudinal polylines, collected into one CurveList for MultiPipe.
  const railYs = [-6, -2, 2, 6];
  railYs.forEach((y, i) => {
    b.node(`rail_${i}`, "curve.catenary", 600, null, {
      from: vecPin(-11, y, 9.5),
      to: vecPin(11, y, 9.5),
      sag: fv(2.2),
      samples: iv(33),
    });
  });
  const longRail = (id: string, x: number): void => {
    b.node(id, "curve.polyline", 600, null, {
      points_json: sv(`[[${x},-8,10.4],[${x},-3,11.3],[${x},3,11.3],[${x},8,10.4]]`),
      closed: bv(false),
    });
  };
  longRail("long_rail_w", -6);
  longRail("long_rail_e", 6);

  b.node("collect", "list.collect_curves", 900, null);
  ["rail_0", "rail_1", "rail_2", "rail_3", "long_rail_w", "long_rail_e"].forEach((curveId, i) => {
    b.wire(curveId, "curve", "collect", `c${i}`);
  });
  b.node("canopy_pipes", "subd.multipipe", 1200, null, {
    radius: fv(0.38),
    radial_segments: iv(8),
    level: iv(1),
    smooth: bv(true),
  });
  b.wire("collect", "curves", "canopy_pipes", "curves");
  const pipeCol = coloured(b, "canopy_color", 1500, "canopy_pipes", "geometry", 232, 226, 214, "MultiPipeCanopy");
  const pipePbr = pbr(b, "canopy_pbr", 1650, pipeCol, "geometry", 1, 0.3, 0.55, "MultiPipeCanopy");
  addViewport("vp_canopy_pipes", "MultiPipeCanopy", "Roof", 232, 226, 214, pipePbr);

  // Translucent glass infill disc floating just under the pipe lattice.
  b.node("glass_disc", "solid.cylinder", 600, null, {
    radius: fv(6.5),
    height: fv(0.18),
    segments: iv(36),
    base: vecPin(0, 0, 10.2),
  });
  const glassCol = coloured(b, "glass_color", 900, "glass_disc", "geometry", 120, 186, 214, "CanopyGlass");
  const glassPbr = pbr(b, "glass_pbr", 1050, glassCol, "geometry", 0.45, 0.08, 0.08, "CanopyGlass");
  addViewport("vp_glass_disc", "CanopyGlass", "Glazing", 120, 186, 214, glassPbr);

  b.execChain(vps);
  return toGraph(
    "showcase_v9_multipipe_canopy",
    "V9 SubD MultiPipe Canopy — six V9 curve.catenary / polyline rails collected into subd.multipipe as one stitched SubD pipe lattice over a translucent glass disc and a solid.shrink_wrap drum.",
    b,
  );
}

/* ===================================================================== */
/* 7. Q-15B Voronoi Geodesic Pavilion: Voronoi canopy over a geodesic dome */
/* ===================================================================== */

function voronoiPavilionGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Stone podium deck.
  b.node("deck", "solid.box", 600, null, {
    width: fv(26),
    depth: fv(26),
    height: fv(0.5),
    center: vecPin(0, 0, 0.25),
  });
  addViewport("vp_deck", "PavilionDeck", "Site", 156, 150, 138, "deck");

  // Glazed drum core glowing through the dome.
  b.node("drum", "solid.cylinder", 600, null, {
    radius: fv(5),
    height: fv(4),
    segments: iv(36),
    base: vecPin(0, 0, 0.5),
  });
  const drumCol = coloured(b, "drum_color", 900, "drum", "geometry", 110, 176, 204, "PavilionGlass");
  const drumPbr = pbr(b, "drum_pbr", 1050, drumCol, "geometry", 0.45, 0.08, 0.08, "PavilionGlass");
  addViewport("vp_drum", "PavilionGlass", "Glazing", 110, 176, 204, drumPbr);

  // Geodesic dome skin (Q-15B solid.geodesic_dome, frequency 2).
  b.node("dome", "solid.geodesic_dome", 600, null, {
    center: vecPin(0, 0, 4),
    radius: fv(6.5),
    frequency: iv(2),
  });
  const domeCol = coloured(b, "dome_color", 900, "dome", "geometry", 168, 182, 194, "GeodesicDome");
  const domePbr = pbr(b, "dome_pbr", 1050, domeCol, "geometry", 1, 0.32, 0.65, "GeodesicDome");
  addViewport("vp_dome", "GeodesicDome", "Roof", 168, 182, 194, domePbr);

  // Corner columns carried up to the canopy ring, repeated 4x around Z.
  b.node("column", "solid.cylinder", 600, null, {
    radius: fv(0.22),
    height: fv(10.4),
    segments: iv(16),
    base: vecPin(8, 8, 0.5),
  });
  const colCol = coloured(b, "column_color", 900, "column", "geometry", 96, 104, 116, "CanopyColumns");
  const colPbr = pbr(b, "column_pbr", 1050, colCol, "geometry", 1, 0.3, 0.7, "CanopyColumns");
  b.node("column_array", "transform.polar_array", 1200, null, {
    count: iv(4),
    center: vecPin(0, 0, 0),
    total_angle_deg: fv(360),
  });
  b.wire(colPbr, "geometry", "column_array", "geometry");
  addViewport("vp_columns", "CanopyColumns", "Structure", 96, 104, 116, "column_array");

  // Voronoi canopy frame: 16 jittered site cells clipped to the canopy
  // square, swept into steel tubes by subd.multipipe (Q-15B curve.voronoi_2d).
  const sites: Array<{ x: number; y: number; z: number }> = [];
  for (let iy = 0; iy < 4; iy += 1) {
    for (let ix = 0; ix < 4; ix += 1) {
      const jitterX = ((ix * 7 + iy * 13) % 5 - 2) * 0.35;
      const jitterY = ((ix * 11 + iy * 3) % 5 - 2) * 0.35;
      sites.push({ x: -6.75 + ix * 4.5 + jitterX, y: -6.75 + iy * 4.5 + jitterY, z: 0 });
    }
  }
  b.node("voronoi", "curve.voronoi_2d", 600, null, {
    sites: { kind: "Vec3List", value: sites },
    bounds_min: vecPin(-9, -9, 10.9),
    bounds_max: vecPin(9, 9, 10.9),
  });
  b.node("canopy_frame", "subd.multipipe", 900, null, {
    radius: fv(0.1),
    radial_segments: iv(6),
    level: iv(1),
    smooth: bv(true),
  });
  b.wire("voronoi", "curves", "canopy_frame", "curves");
  const frameCol = coloured(b, "canopy_color", 1200, "canopy_frame", "geometry", 196, 158, 92, "VoronoiCanopy");
  const framePbr = pbr(b, "canopy_pbr", 1350, frameCol, "geometry", 1, 0.28, 0.6, "VoronoiCanopy");
  addViewport("vp_canopy", "VoronoiCanopy", "Roof", 196, 158, 92, framePbr);

  // Hexagonal pavement inlay on the deck (Q-15B curve.hex_grid).
  b.node("hex", "curve.hex_grid", 600, null, {
    origin: vecPin(-5.2, -5.2, 0.56),
    cols: iv(4),
    rows: iv(4),
    radius: fv(1.2),
  });
  b.node("hex_frame", "subd.multipipe", 900, null, {
    radius: fv(0.045),
    radial_segments: iv(6),
    level: iv(1),
    smooth: bv(true),
  });
  b.wire("hex", "curves", "hex_frame", "curves");
  const hexCol = coloured(b, "hex_color", 1200, "hex_frame", "geometry", 150, 156, 164, "HexPavement");
  const hexPbr = pbr(b, "hex_pbr", 1350, hexCol, "geometry", 1, 0.35, 0.65, "HexPavement");
  addViewport("vp_hex", "HexPavement", "Site", 150, 156, 164, hexPbr);

  // Reflecting pool in front of the drum.
  b.node("pool", "solid.box", 600, null, {
    width: fv(10),
    depth: fv(2),
    height: fv(0.22),
    center: vecPin(0, -9.5, 0.61),
  });
  const poolCol = coloured(b, "pool_color", 900, "pool", "geometry", 104, 182, 212, "PavilionPool");
  const poolPbr = pbr(b, "pool_pbr", 1050, poolCol, "geometry", 0.84, 0.06, 0.05, "PavilionPool");
  addViewport("vp_pool", "PavilionPool", "Water", 104, 182, 212, poolPbr);

  b.execChain(vps);
  return toGraph(
    "showcase_voronoi_geodesic_pavilion",
    "Voronoi Geodesic Pavilion — a Q-15B curve.voronoi_2d canopy frame (subd.multipipe tubes) over a solid.geodesic_dome steel skin and glass drum, with a curve.hex_grid pavement inlay, polar-arrayed corner columns and a reflecting pool.",
    b,
  );
}

/* ===================================================================== */
/* 8. Q-15B Diagrid Waffle Tower: diagrid exoskeleton over a glass core   */
/* ===================================================================== */

function diagridTowerGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  b.node("ground", "solid.box", 600, null, {
    width: fv(46),
    depth: fv(30),
    height: fv(0.3),
    center: vecPin(6, 0, 0.15),
  });
  addViewport("vp_ground", "TowerGround", "Site", 148, 146, 138, "ground");

  // Concrete core inside the glass shaft.
  b.node("core", "solid.cylinder", 600, null, {
    radius: fv(2.5),
    height: fv(29),
    segments: iv(24),
    base: vecPin(0, 0, 0.3),
  });
  const coreCol = coloured(b, "core_color", 900, "core", "geometry", 190, 186, 178, "TowerCore");
  addViewport("vp_core", "TowerCore", "Architecture", 190, 186, 178, coreCol);

  b.node("glass", "solid.cylinder", 600, null, {
    radius: fv(4.6),
    height: fv(28.5),
    segments: iv(36),
    base: vecPin(0, 0, 0.4),
  });
  const glassCol = coloured(b, "glass_color", 900, "glass", "geometry", 110, 176, 204, "TowerGlass");
  const glassPbr = pbr(b, "glass_pbr", 1050, glassCol, "geometry", 0.42, 0.08, 0.1, "TowerGlass");
  addViewport("vp_glass", "TowerGlass", "Glazing", 110, 176, 204, glassPbr);

  // Diamond diagrid exoskeleton tapering from r=8 to r=5 over the 30 m shaft
  // (Q-15B solid.diagrid_frame).
  b.node("diagrid", "solid.diagrid_frame", 600, null, {
    radius_bottom: fv(8),
    radius_top: fv(5),
    height: fv(30),
    u_divisions: iv(12),
    v_divisions: iv(6),
    member_radius: fv(0.28),
  });
  const diagridCol = coloured(b, "diagrid_color", 900, "diagrid", "geometry", 70, 80, 95, "DiagridFrame");
  const diagridPbr = pbr(b, "diagrid_pbr", 1050, diagridCol, "geometry", 1, 0.3, 0.65, "DiagridFrame");
  addViewport("vp_diagrid", "DiagridFrame", "Structure", 70, 80, 95, diagridPbr);

  // Waffle rib slab capping the shaft (Q-15B solid.waffle_ribs under a slab).
  b.node("roof_slab", "solid.box", 600, null, {
    width: fv(11),
    depth: fv(11),
    height: fv(0.4),
    center: vecPin(0, 0, 30.2),
  });
  b.node("waffle", "solid.waffle_ribs", 900, null, {
    nx: iv(5),
    ny: iv(5),
    thickness: fv(0.18),
  });
  b.wire("roof_slab", "geometry", "waffle", "geometry");
  const waffleCol = coloured(b, "waffle_color", 1200, "waffle", "geometry", 176, 168, 152, "WaffleRibs");
  const wafflePbr = pbr(b, "waffle_pbr", 1350, waffleCol, "geometry", 1, 0.45, 0.1, "WaffleRibs");
  addViewport("vp_waffle", "WaffleRibs", "Roof", 176, 168, 152, wafflePbr);

  // Voxel massing study annex beside the tower (Q-15B solid.voxel_massing).
  b.node("annex", "solid.box", 600, null, {
    width: fv(6),
    depth: fv(6),
    height: fv(3),
    center: vecPin(17, 0, 1.8),
  });
  b.node("annex_voxel", "solid.voxel_massing", 900, null, {
    voxel_size: fv(1),
  });
  b.wire("annex", "geometry", "annex_voxel", "geometry");
  const annexCol = coloured(b, "annex_color", 1200, "annex_voxel", "geometry", 196, 158, 92, "VoxelMassing");
  const annexPbr = pbr(b, "annex_pbr", 1350, annexCol, "geometry", 1, 0.4, 0.2, "VoxelMassing");
  addViewport("vp_annex", "VoxelMassing", "Architecture", 196, 158, 92, annexPbr);

  b.execChain(vps);
  return toGraph(
    "showcase_diagrid_waffle_tower",
    "Diagrid Waffle Tower — a Q-15B solid.diagrid_frame diamond exoskeleton (r 8 -> 5, height 30) around a translucent glass shaft and concrete core, capped by a solid.waffle_ribs roof slab, with a solid.voxel_massing annex study.",
    b,
  );
}

/* ===================================================================== */
/* 9. Q-21B V9 Tensile Space-Frame Pavilion: form-found membrane canopy   */
/*    under a double-layer space frame, sun-tracked louvre facade         */
/* ===================================================================== */

function tensilePavilionGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Podium deck.
  b.node("deck", "solid.box", 600, null, {
    width: fv(26),
    depth: fv(20),
    height: fv(0.5),
    center: vecPin(0, 0, 0.25),
  });
  addViewport("vp_deck", "PavilionDeck", "Site", 156, 150, 138, "deck");

  // Glazed core under the membrane.
  b.node("core", "solid.box", 600, null, {
    width: fv(8),
    depth: fv(5),
    height: fv(3),
    center: vecPin(0, 0, 2),
  });
  const coreCol = coloured(b, "core_color", 900, "core", "geometry", 110, 176, 204, "PavilionCoreGlass");
  const corePbr = pbr(b, "core_pbr", 1050, coreCol, "geometry", 0.45, 0.08, 0.08, "PavilionCoreGlass");
  addViewport("vp_core", "PavilionCoreGlass", "Glazing", 110, 176, 204, corePbr);

  // Four slim columns carrying the space frame above the membrane.
  const column = (id: string, x: number, y: number): void => {
    b.node(id, "solid.cylinder", 600, null, {
      radius: fv(0.18),
      height: fv(7),
      segments: iv(16),
      base: vecPin(x, y, 0.5),
    });
    const col = coloured(b, `${id}_color`, 900, id, "geometry", 150, 156, 164, "CanopyColumns");
    const pbrId = pbr(b, `${id}_pbr`, 1050, col, "geometry", 1, 0.32, 0.7, "CanopyColumns");
    addViewport(`vp_${id}`, `CanopyColumns${id.slice(-2).toUpperCase()}`, "Structure", 150, 156, 164, pbrId);
  };
  column("col_sw", -7, -5);
  column("col_se", 7, -5);
  column("col_nw", -7, 5);
  column("col_ne", 7, 5);

  // Anticlastic tensile membrane (Q-21B solid.tensile_membrane): alternating
  // high/low corners relaxed into a saddle canopy over the core.
  b.node("membrane", "solid.tensile_membrane", 600, null, {
    width: fv(15),
    depth: fv(11),
    nx: iv(12),
    ny: iv(10),
    high_z: fv(6.2),
    low_z: fv(4.2),
    load_z: fv(-0.08),
    iterations: iv(40),
  });
  const memCol = coloured(b, "membrane_color", 900, "membrane", "geometry", 238, 232, 218, "TensileMembrane");
  const memPbr = pbr(b, "membrane_pbr", 1050, memCol, "geometry", 0.92, 0.55, 0.05, "TensileMembrane");
  addViewport("vp_membrane", "TensileMembrane", "Roof", 238, 232, 218, memPbr);

  // Double-layer space frame (Q-21B solid.space_frame) floating above the
  // membrane on the four columns.
  b.node("space_frame", "solid.space_frame", 600, null, {
    width: fv(16),
    depth: fv(12),
    depth_z: fv(1.8),
    nx: iv(6),
    ny: iv(4),
    member_radius: fv(0.1),
  });
  b.node("space_frame_move", "transform.move", 900, null, {
    offset: vecPin(0, 0, 7.5),
  });
  b.wire("space_frame", "geometry", "space_frame_move", "geometry");
  const sfCol = coloured(b, "space_frame_color", 1200, "space_frame_move", "geometry", 168, 182, 194, "SpaceFrameRoof");
  const sfPbr = pbr(b, "space_frame_pbr", 1350, sfCol, "geometry", 1, 0.3, 0.72, "SpaceFrameRoof");
  addViewport("vp_space_frame", "SpaceFrameRoof", "Structure", 168, 182, 194, sfPbr);

  // Solar position (Q-20B math.sun_position, Beijing summer-solstice noon)
  // drives the kinetic louvre facade tilt on the south frontage.
  b.node("sun", "math.sun_position", 600, "SunPosition", {
    latitude: fv(39.9),
    month: iv(6),
    day: iv(21),
    hour: fv(12.0),
    north_angle: fv(0.0),
  });
  b.node("louvres", "solid.louvre_facade", 900, null, {
    width: fv(14),
    height: fv(6),
    count: iv(14),
    blade_depth: fv(0.45),
    horizontal: bv(true),
  });
  b.wire("sun", "sun_dir", "louvres", "sun_dir");
  b.node("louvres_move", "transform.move", 1200, null, {
    offset: vecPin(0, -5.5, 0.5),
  });
  b.wire("louvres", "geometry", "louvres_move", "geometry");
  const lvCol = coloured(b, "louvres_color", 1500, "louvres_move", "geometry", 196, 158, 92, "KineticLouvres");
  const lvPbr = pbr(b, "louvres_pbr", 1650, lvCol, "geometry", 1, 0.28, 0.6, "KineticLouvres");
  addViewport("vp_louvres", "KineticLouvres", "Facade", 196, 158, 92, lvPbr);

  b.execChain(vps);
  return toGraph(
    "showcase_v9_tensile_pavilion",
    "V9 Tensile Space-Frame Pavilion — a Q-21B solid.tensile_membrane anticlastic canopy (alternating high/low corners) under a solid.space_frame double-layer truss roof on four columns, with a solid.louvre_facade sun-tracked facade driven by math.sun_position (Beijing, Jun 21 noon) over a glazed core.",
    b,
  );
}

/* ===================================================================== */
/* 10. Q-24B MIT UNA Commercial Cluster: gravity+betweenness anchors,     */
/*     retail podiums & plazas on a street grid, with score heatmap       */
/* ===================================================================== */

function commercialClusterGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Site slab under the 240 x 200 street grid.
  b.node("slab", "solid.box", 600, null, {
    width: fv(260),
    depth: fv(220),
    height: fv(0.5),
    center: vecPin(120, 100, -0.25),
  });
  addViewport("vp_slab", "ClusterSlab", "Site", 156, 150, 138, "slab");

  // MIT UNA analysis (Dijkstra reach + gravity over the street grid).
  b.node("una", "math.una_reach_gravity", 600, "UnaReachGravity", {
    radius: fv(600),
    beta: fv(2),
    nx: iv(9),
    ny: iv(8),
    spacing: fv(30),
  });

  // Automatic commercial cluster: anchors + plazas on the highest scores.
  b.node("cluster", "solid.commercial_cluster", 900, null, {
    width: fv(240),
    depth: fv(200),
    nx: iv(9),
    ny: iv(8),
    anchor_count: iv(4),
    target_far: fv(2.5),
    beta: fv(1),
  });
  const clCol = coloured(b, "cluster_color", 1200, "cluster", "geometry", 196, 150, 96, "CommercialCluster");
  const clPbr = pbr(b, "cluster_pbr", 1350, clCol, "geometry", 1, 0.6, 0.05, "CommercialCluster");
  addViewport("vp_cluster", "CommercialCluster", "Commercial Cluster", 196, 150, 96, clPbr);

  // Gravity+betweenness score heatmap emitted by the same node.
  const hmCol = coloured(b, "heatmap_color", 1200, "cluster", "heatmap", 224, 122, 63, "ClusterHeatmap");
  const hmPbr = pbr(b, "heatmap_pbr", 1350, hmCol, "geometry", 0.85, 0.5, 0, "ClusterHeatmap");
  addViewport("vp_heatmap", "ClusterHeatmap", "Analysis", 224, 122, 63, hmPbr);

  b.execChain(vps);
  return toGraph(
    "showcase_v9_commercial_cluster",
    "MIT UNA Commercial Cluster — a Q-24B solid.commercial_cluster generated by MIT Urban Network Analysis gravity+betweenness scores (anchor hubs, retail podiums and public plazas scaled to FAR 2.5 on a 240 x 200 street grid), analysed with math.una_reach_gravity and visualised by its score heatmap mesh.",
    b,
  );
}

/* ===================================================================== */
/* 11. Q-24B UCL Space Syntax Mall Floorplan: perimeter shops around a    */
/*     central atrium, VGA-certified, with integration heatmap            */
/* ===================================================================== */

function commercialFloorplanGraph(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Site slab under the 120 x 80 mall plate.
  b.node("slab", "solid.box", 600, null, {
    width: fv(132),
    depth: fv(92),
    height: fv(0.5),
    center: vecPin(60, 40, -0.25),
  });
  addViewport("vp_slab", "FloorplanSlab", "Site", 156, 150, 138, "slab");

  // Automatic mall floorplan: shops + atrium + corridor loop.
  b.node("plan", "solid.commercial_floorplan", 900, null, {
    width: fv(120),
    depth: fv(80),
    anchor_count: iv(4),
    atrium_ratio: fv(0.18),
    shop_count: iv(24),
  });
  const plCol = coloured(b, "plan_color", 1200, "plan", "geometry", 196, 170, 132, "CommercialFloorplan");
  const plPbr = pbr(b, "plan_pbr", 1350, plCol, "geometry", 1, 0.55, 0.08, "CommercialFloorplan");
  addViewport("vp_plan", "CommercialFloorplan", "Floorplan", 196, 170, 132, plPbr);

  // VGA certification over the floorplan's own wall curves.
  b.node("vga", "math.vga_analysis", 1200, "FloorplanVGA", {
    width: fv(120),
    depth: fv(80),
    cols: iv(40),
    rows: iv(28),
    bounds_center: vecPin(60, 40, 0),
  });
  b.wire("plan", "wall_curves", "vga", "walls");

  // Integration heatmap raised over the same plan footprint.
  b.node("heat", "solid.heatmap_grid", 1500, null, {
    nx: iv(40),
    ny: iv(28),
    width: fv(120),
    depth: fv(80),
    height: fv(6),
  });
  b.wire("vga", "integration", "heat", "values");
  const htCol = coloured(b, "heat_color", 1800, "heat", "geometry", 63, 174, 214, "FloorplanHeatmap");
  const htPbr = pbr(b, "heat_pbr", 1950, htCol, "geometry", 0.85, 0.5, 0, "FloorplanHeatmap");
  addViewport("vp_heat", "FloorplanHeatmap", "Analysis", 63, 174, 214, htPbr);

  b.execChain(vps);
  return toGraph(
    "showcase_v9_commercial_floorplan",
    "UCL Space Syntax Mall Floorplan — a Q-24B solid.commercial_floorplan (perimeter shops with widened anchors around a central atrium and corridor loop on a 120 x 80 plate) certified by math.vga_analysis over its own wall curves, with the integration field raised as a solid.heatmap_grid.",
    b,
  );
}

/* ------------------------------------------------------------------ */

/* ===================================================================== */
/* 12. Q-26B2 Urban Microclimate Solar Courtyard: stepped 4-wing block    */
/*     (solid.solar_courtyard) with Turbo solar heatmap, plus pedestrian */
/*     wind streamline ribbons (solid.wind_streamlines). Meshes leave    */
/*     via output.mesh = output.viewport; curves via output.curve =      */
/*     output.curve_preview (the catalog's actual output node kinds).    */
/* ===================================================================== */

export function buildSolarCourtyardShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Site slab under the 100 x 80 courtyard site.
  b.node("slab", "solid.box", 600, null, {
    width: fv(112),
    depth: fv(92),
    height: fv(0.5),
    center: vecPin(50, 40, -0.25),
  });
  addViewport("vp_slab", "CourtyardSlab", "Site", 156, 150, 138, "slab");

  // Solar-optimized stepped courtyard block (target FAR 2.6).
  b.node("courtyard", "solid.solar_courtyard", 900, null, {
    site_w: fv(100),
    site_d: fv(80),
    target_far: fv(2.6),
    latitude: fv(39.9),
    south_step_ratio: fv(0.45),
  });
  const cyCol = coloured(b, "courtyard_color", 1200, "courtyard", "geometry", 232, 164, 74, "SolarCourtyard");
  const cyPbr = pbr(b, "courtyard_pbr", 1350, cyCol, "geometry", 1, 0.55, 0.05, "SolarCourtyard");
  addViewport("vp_courtyard", "SolarCourtyard", "Solar Courtyard", 232, 164, 74, cyPbr);

  // Turbo solar heatmap emitted by the same node.
  const hmCol = coloured(b, "solar_heatmap_color", 1200, "courtyard", "heatmap", 251, 126, 33, "SolarCourtyardHeatmap");
  const hmPbr = pbr(b, "solar_heatmap_pbr", 1350, hmCol, "geometry", 0.85, 0.5, 0, "SolarCourtyardHeatmap");
  addViewport("vp_solar_heatmap", "SolarCourtyardHeatmap", "Analysis", 251, 126, 33, hmPbr);

  // Pedestrian wind streamline ribbons + curves over the same site.
  b.node("wind", "solid.wind_streamlines", 900, "WindStreamlines", {
    width: fv(100),
    depth: fv(80),
    wind_dir_deg: fv(315),
    wind_speed: fv(4.5),
    ribbon_count: iv(9),
  });
  const wdCol = coloured(b, "wind_color", 1200, "wind", "geometry", 33, 145, 140, "WindStreamlines");
  const wdPbr = pbr(b, "wind_pbr", 1350, wdCol, "geometry", 0.85, 0.5, 0, "WindStreamlines");
  addViewport("vp_wind", "WindStreamlines", "Wind", 33, 145, 140, wdPbr);

  // output.curve: preview the streamline curves themselves.
  b.node("vp_wind_curves", "output.curve_preview", 2400, "WindCurves", {});
  b.wire("wind", "curves", "vp_wind_curves", "curve");
  vps.push("vp_wind_curves");

  b.execChain(vps);
  return toGraph(
    "showcase_v9_solar_courtyard",
    "Urban Microclimate Solar Courtyard — a Q-26B2 solid.solar_courtyard stepped 4-wing block targeting FAR 2.6 on a 100 x 80 site with its Turbo solar heatmap, plus solid.wind_streamlines pedestrian wind ribbons and curves (Viridis) previewed alongside.",
    b,
  );
}

/* ===================================================================== */
/* 13. Q-27B2 Building Code Tower Core Plan: solid.core_floorplan          */
/*     (geometry + depthmapX egress heatmap + corridor loop curves)       */
/*     with output.viewport meshes and output.curve_preview corridors.    */
/* ===================================================================== */

export function buildTowerCorePlanShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // High-rise central-core leasing floorplan (48 x 36 plate, 24 floors).
  b.node("core", "solid.core_floorplan", 900, null, {
    width: fv(48),
    depth: fv(36),
    floors: iv(24),
    floor_height: fv(4),
    lease_bays: iv(8),
  });
  const coreCol = coloured(b, "core_color", 1200, "core", "geometry", 148, 163, 184, "TowerCorePlan");
  const corePbr = pbr(b, "core_pbr", 1350, coreCol, "geometry", 0.9, 0.55, 0.05, "TowerCorePlan");
  addViewport("vp_core", "TowerCorePlan", "Building Code", 148, 163, 184, corePbr);

  // depthmapX egress heatmap emitted by the same node.
  const hmCol = coloured(b, "core_heatmap_color", 1200, "core", "heatmap", 220, 38, 38, "TowerCoreEgressHeatmap");
  const hmPbr = pbr(b, "core_heatmap_pbr", 1350, hmCol, "geometry", 0.85, 0.5, 0, "TowerCoreEgressHeatmap");
  addViewport("vp_core_heatmap", "TowerCoreEgressHeatmap", "Analysis", 220, 38, 38, hmPbr);

  // output.curve: preview the egress corridor loop curves themselves.
  b.node("vp_corridors", "output.curve_preview", 2400, "CorridorLoop", {});
  b.wire("core", "corridors", "vp_corridors", "curve");
  vps.push("vp_corridors");

  b.execChain(vps);
  return toGraph(
    "showcase_v9_tower_core_plan",
    "Building Code Tower Core Plan — a Q-27B2 solid.core_floorplan high-rise central-core leasing floorplan (48 x 36 plate, 24 floors) with its depthmapX IBC egress heatmap and corridor loop curves previewed alongside.",
    b,
  );
}

/* ===================================================================== */
/* 14. Q-28B2 Funicular Vault Shell: solid.funicular_vault_shell          */
/*     (geometry + Turbo thrust heatmap + thrust rib curves)              */
/*     with output.viewport meshes and output.curve_preview ribs.         */
/* ===================================================================== */

export function buildFunicularVaultShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Funicular thrust-network vault shell (28 x 24 m, 14 x 12 network, oculus 0.18).
  b.node("vault", "solid.funicular_vault_shell", 900, null, {
    span_x: fv(28),
    span_y: fv(24),
    nx: iv(14),
    ny: iv(12),
    load_kn_m2: fv(6.5),
    force_density: fv(16),
    oculus_ratio: fv(0.18),
  });
  const vaultCol = coloured(b, "vault_color", 1200, "vault", "geometry", 210, 192, 168, "FunicularVault");
  const vaultPbr = pbr(b, "vault_pbr", 1350, vaultCol, "geometry", 0.9, 0.6, 0.05, "FunicularVault");
  addViewport("vp_vault", "FunicularVault", "Structural", 210, 192, 168, vaultPbr);

  // Turbo thrust compression heatmap emitted by the same node.
  const hmCol = coloured(b, "vault_heatmap_color", 1200, "vault", "heatmap", 239, 68, 68, "VaultThrustHeatmap");
  const hmPbr = pbr(b, "vault_heatmap_pbr", 1350, hmCol, "geometry", 0.85, 0.5, 0, "VaultThrustHeatmap");
  addViewport("vp_vault_heatmap", "VaultThrustHeatmap", "Analysis", 239, 68, 68, hmPbr);

  // output.curve: preview the thrust rib curves themselves.
  b.node("vp_ribs", "output.curve_preview", 2400, "ThrustRibs", {});
  b.wire("vault", "ribs", "vp_ribs", "curve");
  vps.push("vp_ribs");

  b.execChain(vps);
  return toGraph(
    "showcase_v9_funicular_vault",
    "Funicular Vault Shell — a Q-28B2 solid.funicular_vault_shell thrust-network vault (28 x 24 m, 14 x 12 network, oculus 0.18) with its Turbo thrust compression heatmap and thrust rib curves previewed alongside.",
    b,
  );
}

/* ===================================================================== */
/* 15. Q-29B2 Concert Hall Acoustics: solid.concert_hall_shell           */
/*     (timber hall geometry + Viridis C80 clarity heatmap + rays)       */
/*     with output.viewport meshes and output.curve_preview rays.        */
/* ===================================================================== */

export function buildConcertHallAcousticsShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Parametric concert hall shell (44 x 26 x 16 m, 10 deg rake, 7 canopy panels).
  b.node("hall", "solid.concert_hall_shell", 900, null, {
    length: fv(44),
    width: fv(26),
    height: fv(16),
    rake_deg: fv(10),
    canopy_panels: iv(7),
    canopy_tilt_deg: fv(12),
  });
  const hallCol = coloured(b, "hall_color", 1200, "hall", "geometry", 196, 154, 108, "ConcertHallShell");
  const hallPbr = pbr(b, "hall_pbr", 1350, hallCol, "geometry", 0.9, 0.6, 0.05, "ConcertHallShell");
  addViewport("vp_hall", "ConcertHallShell", "Acoustics", 196, 154, 108, hallPbr);

  // Viridis C80 clarity heatmap emitted by the same node.
  const hmCol = coloured(b, "hall_heatmap_color", 1200, "hall", "heatmap", 34, 197, 94, "ConcertHallC80Heatmap");
  const hmPbr = pbr(b, "hall_heatmap_pbr", 1350, hmCol, "geometry", 0.85, 0.5, 0, "ConcertHallC80Heatmap");
  addViewport("vp_hall_heatmap", "ConcertHallC80Heatmap", "Analysis", 34, 197, 94, hmPbr);

  // output.curve: preview the acoustic reflection rays themselves.
  b.node("vp_rays", "output.curve_preview", 2400, "AcousticRays", {});
  b.wire("hall", "rays", "vp_rays", "curve");
  vps.push("vp_rays");

  b.execChain(vps);
  return toGraph(
    "showcase_v9_concert_hall_acoustics",
    "Concert Hall Acoustics — a Q-29B2 solid.concert_hall_shell timber hall (44 x 26 x 16 m, 10 deg rake, 7 canopy panels) with its Viridis C80 clarity heatmap and acoustic reflection ray curves previewed alongside.",
    b,
  );
}

/* 16. Q-30B-Core 15-Minute District: solid.tod_district_masterplan      */
/*     (TOD massing + Viridis walkshed heatmap + greenway curves)        */
/* ===================================================================== */

export function buildFifteenMinDistrictShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Parametric TOD district (360 x 280 m site, target FAR 3.2, 6 x 4 grid, 22% parks).
  b.node("tod", "solid.tod_district_masterplan", 900, null, {
    site_w: fv(360),
    site_d: fv(280),
    target_far: fv(3.2),
    grid_cols: iv(6),
    grid_rows: iv(4),
    park_ratio: fv(0.22),
  });
  const todCol = coloured(b, "tod_color", 1200, "tod", "geometry", 186, 198, 212, "TodDistrictMassing");
  const todPbr = pbr(b, "tod_pbr", 1350, todCol, "geometry", 1.0, 0.6, 0.05, "TodDistrictMassing");
  addViewport("vp_tod", "TodDistrictMassing", "Urban 15-Min", 186, 198, 212, todPbr);

  // Viridis walkshed heatmap emitted by the same node.
  const hmCol = coloured(b, "tod_heatmap_color", 1200, "tod", "heatmap", 34, 197, 94, "WalkshedIsochroneHeatmap");
  const hmPbr = pbr(b, "tod_heatmap_pbr", 1350, hmCol, "geometry", 1.0, 0.5, 0, "WalkshedIsochroneHeatmap");
  addViewport("vp_tod_heatmap", "WalkshedIsochroneHeatmap", "Analysis", 34, 197, 94, hmPbr);

  // output.curve: preview the greenway axes themselves.
  b.node("vp_greenways", "output.curve_preview", 2400, "GreenwayAxes", {});
  b.wire("tod", "greenways", "vp_greenways", "curve");
  vps.push("vp_greenways");

  b.execChain(vps);
  return toGraph(
    "showcase_v9_fifteen_min_district",
    "15-Minute District — a Q-30B-Core solid.tod_district_masterplan TOD district (360 x 280 m, target FAR 3.2, 6 x 4 grid, 22% parks) with its Viridis walkshed heatmap and greenway curves previewed alongside.",
    b,
  );
}

/* ===================================================================== */
/* 17. Q-31B-Core Kinetic Facade Tower: solid.kinetic_origami_facade      */
/*     (adaptive facade geometry + Turbo solar heatmap + sun rays)       */
/* ===================================================================== */

export function buildKineticFacadeTowerShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Kinetic origami facade tower skin (42 x 28 m, 10 x 7 panels, sun 38 deg / 145 deg).
  b.node("facade", "solid.kinetic_origami_facade", 900, null, {
    facade_w: fv(42),
    facade_h: fv(28),
    cols: iv(10),
    rows: iv(7),
    sun_alt_deg: fv(38),
    sun_az_deg: fv(145),
  });
  const facadeCol = coloured(b, "facade_color", 1200, "facade", "geometry", 192, 206, 218, "KineticOrigamiFacade");
  const facadePbr = pbr(b, "facade_pbr", 1350, facadeCol, "geometry", 0.9, 0.6, 0.05, "KineticOrigamiFacade");
  addViewport("vp_facade", "KineticOrigamiFacade", "Adaptive Facade", 192, 206, 218, facadePbr);

  // Turbo solar shading heatmap emitted by the same node.
  const hmCol = coloured(b, "facade_heatmap_color", 1200, "facade", "heatmap", 249, 115, 22, "FacadeSolarLoadHeatmap");
  const hmPbr = pbr(b, "facade_heatmap_pbr", 1350, hmCol, "geometry", 0.85, 0.5, 0, "FacadeSolarLoadHeatmap");
  addViewport("vp_facade_heatmap", "FacadeSolarLoadHeatmap", "Analysis", 249, 115, 22, hmPbr);

  // output.curve: preview the solar incidence rays themselves.
  b.node("vp_sun_rays", "output.curve_preview", 2400, "SolarIncidenceRays", {});
  b.wire("facade", "sun_rays", "vp_sun_rays", "curve");
  vps.push("vp_sun_rays");

  b.execChain(vps);
  return toGraph(
    "showcase_v9_kinetic_facade_tower",
    "Kinetic Facade Tower — a Q-31B-Core solid.kinetic_origami_facade adaptive tower skin (42 x 28 m, 10 x 7 panels, sun 38 deg / 145 deg) with its Turbo solar-load heatmap and 3D solar incidence rays previewed alongside.",
    b,
  );
}

/* ===================================================================== */
/* 18. Q-32B-Core Transit Concourse Crowd: solid.transit_concourse_hub    */
/*     (concourse massing + Turbo crowd heatmap + pedestrian flows)       */
/* ===================================================================== */

export function buildTransitConcourseCrowdShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const addViewport = (id: string, label: string, layer: string, r: number, g: number, bl: number, src: string): void => {
    vps.push(viewport(b, id, 2400, label, label, layer, r, g, bl));
    b.wire(src, "geometry", id, "geometry");
  };

  // Transit concourse hub (64 x 32 m, 12 m high, 6 gates, 72 agents).
  b.node("concourse", "solid.transit_concourse_hub", 900, null, {
    length: fv(64),
    width: fv(32),
    height: fv(12),
    gate_count: iv(6),
    agent_count: iv(72),
  });
  const concourseCol = coloured(b, "concourse_color", 1200, "concourse", "geometry", 120, 140, 160, "TransitConcourseHub");
  const concoursePbr = pbr(b, "concourse_pbr", 1350, concourseCol, "geometry", 1.0, 0.58, 0.08, "TransitConcourseHub");
  addViewport("vp_concourse", "TransitConcourseHub", "Crowd PedSim", 120, 140, 160, concoursePbr);

  // Turbo crowd-density heatmap emitted by the same node.
  const hmCol = coloured(b, "concourse_heatmap_color", 1200, "concourse", "heatmap", 200, 60, 30, "ConcourseCrowdHeatmap");
  const hmPbr = pbr(b, "concourse_heatmap_pbr", 1350, hmCol, "geometry", 1.0, 0.9, 0, "ConcourseCrowdHeatmap");
  addViewport("vp_concourse_heatmap", "ConcourseCrowdHeatmap", "Analysis", 200, 60, 30, hmPbr);

  // output.curve: preview the pedestrian trajectories themselves.
  b.node("vp_trajectories", "output.curve_preview", 2400, "CrowdTrajectories", {});
  b.wire("concourse", "trajectories", "vp_trajectories", "curve");
  vps.push("vp_trajectories");

  b.execChain(vps);
  return toGraph(
    "showcase_v9_transit_concourse_crowd",
    "Transit Concourse Crowd — a Q-32B-Core solid.transit_concourse_hub vaulted concourse (64 x 32 m, 6 gates, 72 agents) with its Turbo pedestrian-density heatmap and Helbing crowd trajectories previewed alongside.",
    b,
  );
}

/* ===================================================================== */
/* 19. Tidal Hall / 潮汐大厅: waterfront concert pavilion                 */
/*     (double-wave timber portal ribs over a glazed hall on stepped     */
/*      pale-stone plinth with water edge; RibDepth_m -> rib beams)      */
/* ===================================================================== */

export function buildTidalHallShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const box = (
    id: string, label: string, layer: string, rgb: [number, number, number],
    w: number, d: number, h: number, x: number, y: number, z: number,
  ): string => {
    b.node(id, "solid.box", 600, null, {
      width: fv(w), depth: fv(d), height: fv(h), center: vecPin(x, y, z),
    });
    const vp = `vp_${id}`;
    vps.push(viewport(b, vp, 1800, label, label, layer, rgb[0], rgb[1], rgb[2]));
    b.wire(id, "geometry", vp, "geometry");
    return id;
  };

  // Slider wired DIRECTLY to every rib beam's depth (its Y span): the
  // portal overhang past the glazed volume grows/shrinks with RibDepth_m.
  b.node("rib_depth", "input.float_slider", 300, "RibDepth_m", {
    value: fv(17.5), min: fv(14.5), max: fv(20),
  });

  const floor = 1.8; // top of the upper plinth tier
  const timber: [number, number, number] = [172, 118, 74];

  // Site, teal water edge, and three stepped pale-stone plinth tiers.
  box("ground", "WaterfrontGround", "Site", [168, 175, 160], 76, 38, 0.3, 0, 0, -0.15);
  box("water_edge", "WaterEdge", "Waterfront", [62, 148, 168], 70, 4, 0.22, 0, -16.5, 0.11);
  box("plinth_low", "PlinthLow", "Plinth", [205, 198, 182], 64, 28, 0.7, 0, 0, 0.35);
  box("plinth_mid", "PlinthMid", "Plinth", [213, 206, 190], 60, 22, 0.6, 0, 0, 1.0);
  box("plinth_up", "PlinthUpper", "Plinth", [220, 213, 197], 56, 18.5, 0.5, 0, 0, 1.55);
  box("front_deck", "TimberDeckTerrace", "Landscape", [150, 105, 70], 52, 2.2, 0.12, 0, -8, floor + 0.06);
  // Warm inner hall core, seen through the gaps between glass panes.
  box("inner_core", "InnerHallCore", "Architecture", [146, 102, 68], 46, 10.6, 4, 0, 0, floor + 2);

  // Glazed volume: 12 alternating front/back panes per side + end walls.
  for (let i = 0; i < 12; i += 1) {
    const x = -22 + i * 4;
    const pane: [number, number, number] = i % 2 ? [110, 170, 190] : [128, 186, 202];
    box(`glass_f${i}`, `GlassFront${i + 1}`, "Glazing", pane, 3.8, 0.18, 4.4, x, -6.4, floor + 2.2);
    box(`glass_b${i}`, `GlassBack${i + 1}`, "Glazing", pane, 3.8, 0.18, 4.4, x, 6.4, floor + 2.2);
  }
  box("glass_west", "GlassWestEnd", "Glazing", [120, 178, 196], 0.18, 12.8, 4.4, -23.9, 0, floor + 2.2);
  box("glass_east", "GlassEastEnd", "Glazing", [120, 178, 196], 0.18, 12.8, 4.4, 23.9, 0, floor + 2.2);

  // Entrance: dark door panel under a slim canopy on posts (centre rib
  // post at x=0 divides the doorway behind it).
  box("entrance_door", "EntranceDoor", "Entrance", [72, 58, 46], 3.8, 0.3, 3.4, 0, -6.55, floor + 1.7);
  box("entrance_canopy", "EntranceCanopy", "Entrance", [196, 150, 104], 7, 3, 0.18, 0, -8.2, floor + 3.2);
  box("canopy_post_l", "CanopyPostL", "Entrance", timber, 0.22, 0.22, 3.11, -3.2, -9.3, floor + 1.555);
  box("canopy_post_r", "CanopyPostR", "Entrance", timber, 0.22, 0.22, 3.11, 3.2, -9.3, floor + 1.555);

  // 13 timber portal ribs: paired posts + spanning beam. Heights follow a
  // double wave (two humps, valleys at both ends and centre) in builder code.
  const wave = (i: number): number => 7.4 - 1.55 * Math.cos(4 * Math.PI * (i / 12));
  for (let i = 0; i < 13; i += 1) {
    const x = -27 + i * 4.5;
    const h = wave(i);
    box(`rib_post_s${i}`, `RibPostS${i + 1}`, "TimberRibs", timber, 0.55, 0.55, h, x, -7, floor + h / 2);
    box(`rib_post_n${i}`, `RibPostN${i + 1}`, "TimberRibs", timber, 0.55, 0.55, h, x, 7, floor + h / 2);
    const beam = box(`rib_beam${i}`, `RibBeam${i + 1}`, "TimberRibs", timber, 0.55, 17.5, 0.55, x, 0, floor + h + 0.275);
    b.wire("rib_depth", "value", beam, "depth");
  }

  // Stepped double-wave roof segments sit in the bays between ribs, levelled
  // to the lower neighbouring beam so exposed rib beams read in the joints.
  for (let i = 0; i < 12; i += 1) {
    const bottom = floor + Math.min(wave(i), wave(i + 1)) + 0.55;
    box(`wave_roof${i}`, `WaveRoof${i + 1}`, "Roof", [210, 184, 140], 3.9, 17.8, 0.32, -24.75 + i * 4.5, 0, bottom + 0.16);
  }

  b.execChain(vps);
  return toGraph(
    "showcase_tidal_hall",
    "Tidal Hall / 潮汐大厅 — long waterfront concert pavilion: 13 warm-timber portal ribs step in a double-wave profile over a glazed hall and warm inner core, on a stepped pale-stone plinth with teal water edge. RibDepth_m (14.5..20 m) is wired directly to every rib beam depth.",
    b,
  );
}

/* ===================================================================== */
/* 20. Sky Terraces / 云阶双塔: twin staggered terraced towers            */
/*     (dark glass cores, light cantilever slabs, planted balconies,     */
/*      skybridge, shared podium; BalconyWidth_m -> balcony widths)      */
/* ===================================================================== */

export function buildSkyTerracesShowcase(): BlueprintGraph {
  const b = createBuilder();
  const vps: string[] = [];
  const box = (
    id: string, label: string, layer: string, rgb: [number, number, number],
    w: number, d: number, h: number, x: number, y: number, z: number,
  ): string => {
    b.node(id, "solid.box", 600, null, {
      width: fv(w), depth: fv(d), height: fv(h), center: vecPin(x, y, z),
    });
    const vp = `vp_${id}`;
    vps.push(viewport(b, vp, 1800, label, label, layer, rgb[0], rgb[1], rgb[2]));
    b.wire(id, "geometry", vp, "geometry");
    return id;
  };

  // Slider wired DIRECTLY to every balcony width (and its planter, which
  // sits on the balcony front edge and follows the same span).
  b.node("balcony_width", "input.float_slider", 300, "BalconyWidth_m", {
    value: fv(8), min: fv(5), max: fv(11),
  });

  const base = 2.2; // top of the shared upper podium

  // Site, two-tier shared podium, dark lobby band, entrance canopy + step.
  box("ground", "SiteGround", "Site", [176, 182, 170], 80, 56, 0.3, 0, 0, -0.15);
  box("podium_low", "PodiumLow", "Podium", [203, 198, 186], 62, 34, 1.2, 0, 0, 0.6);
  box("podium_up", "PodiumUpper", "Podium", [214, 209, 197], 54, 28, 1.0, 0, 0, 1.7);
  box("lobby", "PodiumLobbyGlass", "Glazing", [52, 78, 94], 38, 19, 2.7, 0, 0, base + 1.35);
  box("entrance_step", "EntranceStep", "Podium", [210, 205, 193], 14, 1.6, 0.6, 0, -17.8, 0.3);
  box("entrance_canopy", "EntranceCanopy", "Entrance", [232, 230, 220], 16, 5, 0.25, 0, -12, 5.2);
  box("canopy_post_l", "CanopyPostL", "Entrance", [70, 80, 90], 0.25, 0.25, 2.875, -6.5, -13.8, base + 1.4375);
  box("canopy_post_r", "CanopyPostR", "Entrance", [70, 80, 90], 0.25, 0.25, 2.875, 6.5, -13.8, base + 1.4375);

  // Podium roof gardens: perimeter green strips with small trees.
  const greenA: [number, number, number] = [72, 138, 80];
  const greenB: [number, number, number] = [92, 158, 88];
  box("garden_s", "GardenSouth", "Landscape", greenA, 46, 2, 0.25, 0, -12.5, base + 0.125);
  box("garden_n", "GardenNorth", "Landscape", greenB, 46, 2, 0.25, 0, 12.5, base + 0.125);
  box("garden_w", "GardenWest", "Landscape", greenB, 2, 20, 0.25, -25.5, 0, base + 0.125);
  box("garden_e", "GardenEast", "Landscape", greenA, 2, 20, 0.25, 25.5, 0, base + 0.125);
  [-15, 15].forEach((x, xi) => {
    [-12.5, 12.5].forEach((y, yi) => {
      box(`tree_trunk_${xi}${yi}`, `TreeTrunk${xi}${yi}`, "Landscape", [110, 84, 60], 0.18, 0.18, 1.1, x, y, base + 0.8);
      box(`tree_top_${xi}${yi}`, `TreeCanopy${xi}${yi}`, "Landscape", yi ? greenB : greenA, 1.5, 1.5, 1.1, x, y, base + 1.9);
    });
  });

  // Dark glass cores in three setback tiers per tower (B starts lower/shorter
  // and sits south-east of A). Light fins flank the two lower tiers.
  const cores = [
    { id: "A1", x: -16, y: 2, w: 12, d: 10, h: 14, z: base },
    { id: "A2", x: -16.5, y: 2, w: 10, d: 8.5, h: 12, z: 16.2 },
    { id: "A3", x: -17, y: 2.5, w: 8, d: 7, h: 10, z: 28.2 },
    { id: "B1", x: 16, y: -2, w: 11, d: 9, h: 11, z: base },
    { id: "B2", x: 16.5, y: -2, w: 9, d: 7.5, h: 10, z: 13.2 },
    { id: "B3", x: 17, y: -1.5, w: 7.5, d: 6.5, h: 7, z: 23.2 },
  ];
  cores.forEach((c, idx) => {
    box(`core_${c.id}`, `Tower${c.id}Core`, "TowerCores", [43, 63, 80], c.w, c.d, c.h, c.x, c.y, c.z + c.h / 2);
    if (idx % 3 !== 2) {
      box(`fin_${c.id}_l`, `CoreFin${c.id}L`, "FacadeFins", [198, 205, 210], 0.35, 0.2, c.h, c.x - c.w / 2 + 0.45, c.y - c.d / 2 - 0.08, c.z + c.h / 2);
      box(`fin_${c.id}_r`, `CoreFin${c.id}R`, "FacadeFins", [198, 205, 210], 0.35, 0.2, c.h, c.x + c.w / 2 - 0.45, c.y - c.d / 2 - 0.08, c.z + c.h / 2);
    }
  });

  // Light cantilever terrace slabs: plan size shrinks/shifts at each setback.
  const slabGroups = [
    { t: "A", cx: -16, cy: 2, w: 13.6, d: 11.6, levels: [5, 8, 11, 14] },
    { t: "A", cx: -16.5, cy: 2, w: 11.6, d: 10.1, levels: [19, 22, 25] },
    { t: "A", cx: -17, cy: 2.5, w: 9.6, d: 8.6, levels: [31, 34, 37] },
    { t: "B", cx: 16, cy: -2, w: 12.6, d: 10.6, levels: [5, 8, 11] },
    { t: "B", cx: 16.5, cy: -2, w: 10.6, d: 9.1, levels: [16, 19, 22] },
    { t: "B", cx: 17, cy: -1.5, w: 9.1, d: 8.1, levels: [25, 28] },
  ];
  slabGroups.forEach((g, gi) => {
    g.levels.forEach((z, li) => {
      box(`slab_${g.t}${gi}_${li}`, `TerraceSlab${g.t}${gi + 1}L${li + 1}`, "TerraceSlabs", [232, 230, 220], g.w, g.d, 0.35, g.cx, g.cy, z);
    });
  });
  // Crown slabs + dark mechanical penthouses.
  box("crown_a", "CrownSlabA", "TerraceSlabs", [232, 230, 220], 9.6, 8.6, 0.5, -17, 2.5, 38.4);
  box("mech_a", "PenthouseA", "TowerCores", [70, 62, 54], 5, 4, 1.4, -17, 2.5, 39.35);
  box("crown_b", "CrownSlabB", "TerraceSlabs", [232, 230, 220], 9.1, 8.1, 0.5, 17, -1.5, 30.45);
  box("mech_b", "PenthouseB", "TowerCores", [70, 62, 54], 4.5, 3.5, 1.2, 17, -1.5, 31.3);

  // South balconies cantilevered from selected slabs, each with a planted
  // front-edge planter. Both widths follow the BalconyWidth_m slider.
  const balconies = [
    { id: "Alo", x: -16, south: -3.8, z: 8 },
    { id: "Amid", x: -16, south: -3.8, z: 14 },
    { id: "Aup", x: -16.5, south: -3.05, z: 22 },
    { id: "Atop", x: -17, south: -1.8, z: 34 },
    { id: "Blo", x: 16, south: -7.3, z: 8 },
    { id: "Bmid", x: 16.5, south: -6.55, z: 19 },
    { id: "Btop", x: 17, south: -5.55, z: 28 },
  ];
  balconies.forEach((bal, i) => {
    const id = box(`balcony_${bal.id}`, `Balcony${bal.id}`, "Balconies", [228, 220, 202], 8, 2, 0.3, bal.x, bal.south - 0.95, bal.z);
    b.wire("balcony_width", "value", id, "width");
    const planter = box(`planter_${bal.id}`, `BalconyPlanter${bal.id}`, "Greenery", i % 2 ? greenB : greenA, 7.6, 0.55, 0.38, bal.x, bal.south - 1.675, bal.z + 0.34);
    b.wire("balcony_width", "value", planter, "width");
  });

  // Planted strips on every setback ledge (lower core roof, south face).
  box("ledge_a1", "SetbackPlanterA1", "Greenery", greenA, 9, 0.6, 0.35, -16.25, -2.62, 16.375);
  box("ledge_a2", "SetbackPlanterA2", "Greenery", greenB, 7.5, 0.9, 0.35, -16.75, -1.65, 28.375);
  box("ledge_b1", "SetbackPlanterB1", "Greenery", greenB, 8.5, 0.6, 0.35, 16.25, -6.12, 13.375);
  box("ledge_b2", "SetbackPlanterB2", "Greenery", greenA, 7, 0.7, 0.35, 16.75, -5.25, 23.375);

  // Skybridge at z=20 (both towers' second tiers): floor, glazed sides with
  // steel fins, and a light roof slab, bearing on the two cores.
  box("bridge_floor", "SkybridgeFloor", "Skybridge", [232, 230, 220], 24, 3.2, 0.4, 0.5, 0, 20.2);
  box("bridge_glass_s", "SkybridgeGlassS", "Skybridge", [125, 185, 205], 24, 0.18, 2.3, 0.5, -1.6, 21.55);
  box("bridge_glass_n", "SkybridgeGlassN", "Skybridge", [125, 185, 205], 24, 0.18, 2.3, 0.5, 1.6, 21.55);
  box("bridge_roof", "SkybridgeRoof", "Skybridge", [232, 230, 220], 24, 3.6, 0.3, 0.5, 0, 22.85);
  [-8, -2.7, 2.7, 8].forEach((x, i) => {
    box(`bridge_fin${i}`, `SkybridgeFin${i + 1}`, "Skybridge", [70, 80, 90], 0.22, 0.24, 2.3, x, -1.72, 21.55);
  });

  b.execChain(vps);
  return toGraph(
    "showcase_sky_terraces",
    "Sky Terraces / 云阶双塔 — two asymmetric staggered terraced towers with dark glass cores, light cantilever slabs shrinking at each setback, planted balconies and setback greenery, a glazed skybridge, and a shared stepped podium. BalconyWidth_m (5..11 m) is wired directly to every balcony and planter width.",
    b,
  );
}

export function getShowcaseBlueprint(id: ShowcaseId): BlueprintGraph {
  switch (id) {
    case "kinetic":
      return kineticGraph();
    case "unite":
      return uniteGraph();
    case "som":
      return somGraph();
    case "harbin":
      return harbinGraph();
    case "catenary_pavilion":
      return catenaryPavilionGraph();
    case "multipipe_canopy":
      return multipipeCanopyGraph();
    case "voronoi_pavilion":
      return voronoiPavilionGraph();
    case "diagrid_tower":
      return diagridTowerGraph();
    case "tensile_pavilion":
      return tensilePavilionGraph();
    case "commercial_cluster":
      return commercialClusterGraph();
    case "commercial_floorplan":
      return commercialFloorplanGraph();
    case "solar_courtyard":
      return buildSolarCourtyardShowcase();
    case "tower_core_plan":
      return buildTowerCorePlanShowcase();
    case "funicular_vault":
      return buildFunicularVaultShowcase();
    case "concert_hall_acoustics":
      return buildConcertHallAcousticsShowcase();
    case "fifteen_min_district":
      return buildFifteenMinDistrictShowcase();
    case "kinetic_facade_tower":
      return buildKineticFacadeTowerShowcase();
    case "transit_concourse_crowd":
      return buildTransitConcourseCrowdShowcase();
    case "tidal_hall":
      return buildTidalHallShowcase();
    case "sky_terraces":
      return buildSkyTerracesShowcase();
  }
}
