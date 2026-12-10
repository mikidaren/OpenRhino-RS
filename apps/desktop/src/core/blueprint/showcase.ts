/*
 * Built-in architectural showcase graphs (File -> Showcase).
 *
 * Four lightweight, 100% browser-compatible BlueprintGraphs built only from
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
import { bv, fv, iv, sv, vecPin } from "./catalog";

export type ShowcaseId = "kinetic" | "unite" | "som" | "harbin" | "henderson";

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

/* ------------------------------------------------------------------ */

function hendersonLoftGraph(): BlueprintGraph {
  const b = createBuilder();
  // Photo-derived sections from the facade study. Both modes share the
  // same wire inputs, so the toggle isolates the change in loft method.
  const profiles = [
    [10, 14.3, 12, -2, 0.025, -0.15],
    [43, 20.3, 16.3, -2, 0.070, -0.10],
    [106, 19.3, 16, 0.5, 0.055, 0.07],
    [187.1, 21.6, 17.5, 1.2, 0.075, 0.13],
  ];
  const precision = (n: number) => Math.round(n * 1000) / 1000;
  const sections = profiles.map(([z, rx, ry, cx, amplitude, shift], index) => {
    const points = Array.from({ length: 144 }, (_, i) => {
      const angle = (2 * Math.PI * i) / 144 - shift;
      const c = Math.cos(angle);
      const s = Math.sin(angle);
      const petal = Math.cos(12 * angle + 0.38);
      const r = (1 + amplitude * petal + 0.018 * Math.cos(5 * angle + 1.6))
        / (Math.abs(c) ** 3.05 + Math.abs(s) ** 3.05) ** (1 / 3.05);
      const crown = index === 3 ? 1.8 * petal + 1.2 * Math.cos(angle + 0.8) : 0;
      return [cx + rx * c * r, ry * s * r, z + crown].map(precision);
    });
    if (index === 3) {
      const offset = 190 - Math.max(...points.map((point) => point[2]));
      for (const point of points) point[2] = precision(point[2] + offset);
    }
    return b.node(`ring_${index}`, "curve.polyline", 0, `Section ${index + 1}`, {
      points_json: sv(JSON.stringify(points)), closed: bv(true),
    });
  });
  b.node("section_list", "list.collect_curves", 340, "Ordered sections");
  b.node("smooth", "nurbs.loft", 640, "Smooth NURBS skin", {
    smooth_sections: bv(true), u_samples: iv(72), v_samples: iv(36), chord_error: fv(0.04),
    rings: iv(36), seams: iv(12),
  });
  b.node("ruled", "solid.loft_sections", 640, "Original straight sections", { cap: bv(false) });
  b.node("compare", "input.bool_toggle", 0, "Use smooth loft", { value: bv(true) });
  b.node("event", "event.on_build", 0, null);
  b.node("branch", "flow.branch", 340, "Compare loft methods");
  const glass = { r: fv(55), g: fv(115), b: fv(179), opacity: fv(1), roughness: fv(0.28), metalness: fv(0.10) };
  b.node("smooth_glass", "material.pbr", 930, "Identical material", glass);
  b.node("ruled_glass", "material.pbr", 930, "Identical material", glass);
  const exact = viewport(b, "vp_smooth", 950, "Smooth", "The Henderson · smooth NURBS skin", "Glass", 55, 115, 179);
  const ruled = viewport(b, "vp_ruled", 950, "Ruled", "The Henderson · straight section mesh", "Glass", 55, 115, 179);
  for (const [i, id] of sections.entries()) {
    b.wire(id, "curve", "section_list", `c${i}`);
    b.wire(id, "curve", "ruled", ["a", "b", "c", "d"][i]);
  }
  b.wire("section_list", "curves", "smooth", "curves");
  b.wire("smooth", "geometry", "smooth_glass", "geometry");
  b.wire("ruled", "geometry", "ruled_glass", "geometry");
  b.wire("smooth_glass", "geometry", exact, "geometry");
  b.wire("ruled_glass", "geometry", ruled, "geometry");
  b.wire("event", "exec", "branch", "exec");
  b.wire("compare", "value", "branch", "condition");
  b.wire("branch", "true_exec", exact, "exec");
  b.wire("branch", "false_exec", ruled, "exec");
  b.node("guides_on", "input.bool_toggle", 620, "Show façade guides", { value: bv(false) });
  b.node("guides_branch", "flow.branch", 1270, "Toggle façade curves");
  b.node("ring_preview", "output.curve_preview", 1560, "Horizontal guides");
  b.node("seam_preview", "output.curve_preview", 1850, "Vertical guides");
  b.wire(exact, "exec", "guides_branch", "exec");
  b.wire("guides_on", "value", "guides_branch", "condition");
  b.wire("guides_branch", "true_exec", "ring_preview", "exec");
  b.wire("ring_preview", "exec", "seam_preview", "exec");
  b.wire("smooth", "rings", "ring_preview", "curve");
  b.wire("smooth", "seams", "seam_preview", "curve");
  const positions: Record<string, [number, number]> = {
    ring_0: [0, 0], ring_1: [0, 150], ring_2: [0, 300], ring_3: [0, 450],
    event: [0, 625],
    compare: [310, 0], section_list: [310, 150], guides_on: [310, 625],
    branch: [620, 0], smooth: [620, 155], ruled: [620, 650],
    smooth_glass: [930, 100], ruled_glass: [930, 535],
    vp_smooth: [1240, 155], vp_ruled: [1240, 585], guides_branch: [1550, 155],
    ring_preview: [1860, 155], seam_preview: [1860, 315],
  };
  for (const node of b.nodes) node.position = positions[node.id];
  return toGraph("The Henderson — Loft comparison", "Toggle Use smooth loft to compare the two surfaces. Both use the same four reference sections.", b);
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
    case "henderson":
      return hendersonLoftGraph();
  }
}
