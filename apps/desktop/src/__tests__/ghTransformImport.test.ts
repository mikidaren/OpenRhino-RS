import { describe, expect, it } from "vitest";
import { buildCatalog, vecPin } from "../core/blueprint/catalog";
import {
  GH_COMPONENT_MAP,
  GH_UNMAPPED_KIND,
  parseGhxString,
  type GhImportResult,
} from "../core/blueprint/ghImport";
import type { NodeInstance } from "../types/blueprint";

/*
 * Behavioral regression for Grasshopper Transform import from real GHX.
 *
 * The fixtures below use the GH_IO chunk format Grasshopper actually
 * writes: an Archive > Definition > DefinitionObjects tree of
 * `<chunk name="Object">` elements, each holding a Container chunk with
 * InstanceGuid/ID_Guid/Name/NickName items, an Attributes chunk, and one
 * `<chunk name="Param">` per parameter (inputs first, then outputs).
 * Baked values are nested-item XML (gh_double / gh_vector3d / gh_plane),
 * and wires are Param "Source" items referencing the source *parameter*
 * InstanceGuid — exactly as GH saves them.
 *
 * All GUIDs in these fixtures are arbitrary dummy identifiers standing
 * in for whatever a file happens to contain. The importer must identify
 * components by Name/NickName plus serialized ports, never by mapping
 * these (or any invented) GUIDs to component classes.
 */

function gid(n: number): string {
  const part = (v: number, w: number) => String(v).padStart(w, "0");
  return `${part(n, 8)}-0000-4000-8000-${part(n, 12)}`;
}

const DUMMY_PARAM_TYPE_GUID = gid(9000);

interface ParamSpec {
  name: string;
  nick: string;
  guid: string;
  sources?: readonly string[];
  /** Extra <item> XML inside the Param chunk (baked value etc.). */
  valueXml?: string;
}

function paramChunk(index: number, spec: ParamSpec): string {
  const entries: string[] = [
    `<item name="Name" type_name="gh_string" type_code="10">${spec.name}</item>`,
    `<item name="NickName" type_name="gh_string" type_code="10">${spec.nick}</item>`,
    `<item name="Type" type_name="gh_guid" type_code="9">${DUMMY_PARAM_TYPE_GUID}</item>`,
    `<item name="InstanceGuid" type_name="gh_guid" type_code="9">${spec.guid}</item>`,
  ];
  const sources = spec.sources ?? [];
  if (sources.length > 0) {
    entries.push(
      `<item name="SourceCount" type_name="gh_int32" type_code="3">${sources.length}</item>`,
    );
    sources.forEach((source, i) => {
      entries.push(
        `<item name="Source" type_name="gh_guid" type_code="9" index="${i}">${source}</item>`,
      );
    });
  }
  if (spec.valueXml) entries.push(spec.valueXml);
  return `<chunk name="Param" index="${index}"><items count="${entries.length}">${entries.join("")}</items></chunk>`;
}

interface ObjectSpec {
  instanceGuid: string;
  name: string;
  nick: string;
  idGuid?: string;
  bounds?: readonly [number, number, number, number];
  inputs?: readonly ParamSpec[];
  outputs?: readonly ParamSpec[];
  containerItemsXml?: string;
}

function objectChunk(index: number, spec: ObjectSpec): string {
  const params = [...(spec.inputs ?? []), ...(spec.outputs ?? [])].map((p, i) =>
    paramChunk(i, p),
  );
  const attrs = spec.bounds
    ? `<chunk name="Attributes"><items count="1"><item name="Bounds" type_name="gh_drawing_rectanglef" type_code="32"><X>${spec.bounds[0]}</X><Y>${spec.bounds[1]}</Y><Width>${spec.bounds[2]}</Width><Height>${spec.bounds[3]}</Height></item></items></chunk>`
    : `<chunk name="Attributes"><items count="1"><item name="Pivot" type_name="gh_drawing_pointf" type_code="31"><X>60</X><Y>80</Y></item></items></chunk>`;
  const guidItem = spec.idGuid
    ? `<item name="GUID" type_name="gh_guid" type_code="9">${spec.idGuid}</item>`
    : "";
  const containerItems: string[] = [
    `<item name="InstanceGuid" type_name="gh_guid" type_code="9">${spec.instanceGuid}</item>`,
  ];
  if (spec.idGuid) {
    containerItems.push(
      `<item name="ID_Guid" type_name="gh_guid" type_code="9">${spec.idGuid}</item>`,
    );
  }
  containerItems.push(
    `<item name="Name" type_name="gh_string" type_code="10">${spec.name}</item>`,
    `<item name="NickName" type_name="gh_string" type_code="10">${spec.nick}</item>`,
    `<item name="Description" type_name="gh_string" type_code="10">${spec.name} component</item>`,
  );
  if (spec.containerItemsXml) containerItems.push(spec.containerItemsXml);
  const innerChunks = [attrs, ...params];
  return (
    `<chunk name="Object" index="${index}">` +
    `<items count="${spec.idGuid ? 2 : 1}">${guidItem}<item name="Name" type_name="gh_string" type_code="10">${spec.name}</item></items>` +
    `<chunks count="1"><chunk name="Container">` +
    `<items count="${containerItems.length}">${containerItems.join("")}</items>` +
    `<chunks count="${innerChunks.length}">${innerChunks.join("")}</chunks>` +
    `</chunk></chunks></chunk>`
  );
}

function realGhx(objects: readonly string[], docName = "Transform Study"): string {
  return (
    `<?xml version="1.0" encoding="utf-8" standalone="yes"?>` +
    `<Archive name="Root">` +
    `<items count="1"><item name="ArchiveVersion" type_name="gh_version" type_code="80"><Major>0</Major><Minor>2</Minor><Revision>2</Revision></item></items>` +
    `<chunks count="1"><chunk name="Definition">` +
    `<items count="1"><item name="plugin_version" type_name="gh_string" type_code="10">1.0.0008</item></items>` +
    `<chunks count="2">` +
    `<chunk name="DocumentHeader"><items count="2">` +
    `<item name="DocumentID" type_name="gh_guid" type_code="9">${gid(9001)}</item>` +
    `<item name="Name" type_name="gh_string" type_code="10">${docName}</item>` +
    `</items></chunk>` +
    `<chunk name="DefinitionObjects">` +
    `<items count="1"><item name="ObjectCount" type_name="gh_int32" type_code="3">${objects.length}</item></items>` +
    `<chunks count="${objects.length}">${objects.join("")}</chunks>` +
    `</chunk>` +
    `</chunks></chunk></chunks></Archive>`
  );
}

const doubleItem = (name: string, value: number): string =>
  `<item name="${name}" type_name="gh_double" type_code="10">${value}</item>`;
const intItem = (name: string, value: number): string =>
  `<item name="${name}" type_name="gh_int32" type_code="3">${value}</item>`;
const xyzXml = (v: readonly [number, number, number]): string =>
  `<X>${v[0]}</X><Y>${v[1]}</Y><Z>${v[2]}</Z>`;
const vecItem = (name: string, v: readonly [number, number, number]): string =>
  `<item name="${name}" type_name="gh_vector3d" type_code="31">${xyzXml(v)}</item>`;
const planeItem = (
  origin: readonly [number, number, number],
  normal: readonly [number, number, number],
): string =>
  `<item name="Plane" type_name="gh_plane" type_code="36">` +
  `<Origin>${xyzXml(origin)}</Origin>` +
  `<XAxis>${xyzXml([1, 0, 0])}</XAxis><YAxis>${xyzXml([0, 1, 0])}</YAxis>` +
  `<ZAxis>${xyzXml(normal)}</ZAxis></item>`;

/** A GH Box whose output param guid every transform below can source from. */
function boxChunk(index: number, instance: string, outParam: string): string {
  return objectChunk(index, {
    instanceGuid: instance,
    name: "Box",
    nick: "Box",
    inputs: [
      { name: "X Size", nick: "X", guid: gid(101), valueXml: doubleItem("Value", 4) },
      { name: "Y Size", nick: "Y", guid: gid(102), valueXml: doubleItem("Value", 3) },
      { name: "Z Size", nick: "Z", guid: gid(103), valueXml: doubleItem("Value", 2) },
    ],
    outputs: [{ name: "Box", nick: "B", guid: outParam }],
  });
}

function byId(result: GhImportResult, id: string): NodeInstance | undefined {
  return result.graph.nodes.find((n) => n.id === id);
}

function numParam(node: NodeInstance | undefined, pin: string): number | undefined {
  const v = node?.params[pin];
  return v?.kind === "Float" || v?.kind === "Int" ? v.value : undefined;
}

function wireTo(result: GhImportResult, toId: string, toPin: string) {
  return result.graph.wires.find((w) => w.to_node === toId && w.to_pin === toPin);
}

/* ------------------------------------------------------------------ */

describe("GH transform component map vs catalog pins", () => {
  it("maps the native Grasshopper transforms to the exact catalog kinds", () => {
    expect(GH_COMPONENT_MAP.Move).toBe("transform.move");
    expect(GH_COMPONENT_MAP.Rotate).toBe("transform.rotate_axis");
    expect(GH_COMPONENT_MAP.RotateAxis).toBe("transform.rotate_axis");
    expect(GH_COMPONENT_MAP.RotateZ).toBe("transform.rotate_z");
    expect(GH_COMPONENT_MAP.Scale).toBe("transform.scale");
    expect(GH_COMPONENT_MAP.ScaleNU).toBe("transform.scale");
    expect(GH_COMPONENT_MAP.Mirror).toBe("transform.mirror");
    expect(GH_COMPONENT_MAP.Twist).toBe("transform.twist");
    expect(GH_COMPONENT_MAP.LinearArray).toBe("transform.linear_array");
    expect(GH_COMPONENT_MAP.PolarArray).toBe("transform.polar_array");
  });

  it("does not offer the incompatible name look-alikes at all", () => {
    // GH Orient re-planes geometry (source plane -> target plane); catalog
    // transform.orient tilts/faces/translates. GH "Array" is a 2-D X/Y
    // array. Neither may be substituted by name alone.
    expect(GH_COMPONENT_MAP.Orient).toBeUndefined();
    expect(GH_COMPONENT_MAP.Array).toBeUndefined();
  });

  it("catalog transform pins match the GH ports the importer maps onto", () => {
    const specs = new Map(buildCatalog().map((s) => [s.kind, s]));
    const inputs = (kind: string) => specs.get(kind)?.inputs.map((p) => p.id);
    expect(inputs("transform.move")).toEqual(["geometry", "offset"]);
    expect(inputs("transform.rotate_axis")).toEqual([
      "geometry",
      "origin",
      "axis",
      "angle_deg",
    ]);
    expect(inputs("transform.scale")).toEqual(["geometry", "factor", "center"]);
    expect(inputs("transform.twist")).toEqual(["geometry", "angle_deg"]);
    expect(inputs("transform.linear_array")).toEqual(["geometry", "count", "step"]);
    // Native polar arrays now support an explicit arbitrary axis, defaulting to +Z.
    expect(inputs("transform.polar_array")).toEqual([
      "geometry",
      "count",
      "center",
      "total_angle_deg",
      "axis",
    ]);
    expect(specs.get("transform.polar_array")?.inputs.find(p=>p.id==="axis")).toMatchObject({pin_type:"Vec3",default_value:vecPin(0,0,1)});
    expect(inputs("transform.mirror")).toEqual(["geometry", "origin", "normal"]);
  });
});

describe("real GHX chunk-format Transform import", () => {
  const BOX = gid(1);
  const BOX_OUT = gid(2);
  const VEC_PARAM = gid(3);
  const VEC_OUT = gid(4);
  const MOVE = gid(5);
  const ROTATE = gid(6);
  const SCALE = gid(7);
  const TWIST = gid(8);
  const LINEAR = gid(9);
  const POLAR = gid(10);

  function megaFixture(): string {
    return realGhx([
      boxChunk(0, BOX, BOX_OUT),
      objectChunk(1, {
        instanceGuid: VEC_PARAM,
        name: "Vector",
        nick: "V",
        containerItemsXml: vecItem("Value", [4, 5, 6]),
        outputs: [{ name: "Vector", nick: "V", guid: VEC_OUT }],
      }),
      objectChunk(2, {
        instanceGuid: MOVE,
        name: "Move",
        nick: "Move",
        bounds: [200, 100, 248, 180],
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(201), sources: [BOX_OUT] },
          { name: "Vector", nick: "T", guid: gid(202), sources: [VEC_OUT] },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(203) }],
      }),
      objectChunk(3, {
        instanceGuid: ROTATE,
        name: "Rotate",
        nick: "Rotate",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(301), sources: [BOX_OUT] },
          {
            name: "Plane",
            nick: "P",
            guid: gid(302),
            valueXml: planeItem([1, 2, 3], [0, 1, 0]),
          },
          {
            name: "Angle",
            nick: "A",
            guid: gid(303),
            valueXml: doubleItem("Value", Math.PI / 2),
          },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(304) }],
      }),
      objectChunk(4, {
        instanceGuid: SCALE,
        name: "Scale",
        nick: "Scale",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(401), sources: [BOX_OUT] },
          {
            name: "Center",
            nick: "C",
            guid: gid(402),
            valueXml: vecItem("Value", [1, 0, 0]),
          },
          {
            name: "Factor",
            nick: "F",
            guid: gid(403),
            valueXml: doubleItem("Value", 2.5),
          },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(404) }],
      }),
      objectChunk(5, {
        instanceGuid: TWIST,
        name: "Twist",
        nick: "Twist",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(501), sources: [BOX_OUT] },
          {
            name: "Angle",
            nick: "A",
            guid: gid(502),
            valueXml: doubleItem("Value", Math.PI),
          },
          { name: "Start", nick: "S", guid: gid(503) },
          { name: "End", nick: "E", guid: gid(504) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(505) }],
      }),
      objectChunk(6, {
        instanceGuid: LINEAR,
        name: "Linear Array",
        nick: "Linear Array",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(601), sources: [BOX_OUT] },
          { name: "Vector", nick: "V", guid: gid(602), valueXml: vecItem("Value", [3, 0, 0]) },
          { name: "Count", nick: "N", guid: gid(603), valueXml: intItem("Value", 5) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(604) }],
      }),
      objectChunk(7, {
        instanceGuid: POLAR,
        name: "Polar Array",
        nick: "Polar Array",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(701), sources: [BOX_OUT] },
          { name: "Center", nick: "C", guid: gid(702), valueXml: vecItem("Value", [1, 2, 0]) },
          { name: "Axis", nick: "Ax", guid: gid(703) },
          {
            name: "Angle",
            nick: "A",
            guid: gid(704),
            valueXml: doubleItem("Value", Math.PI),
          },
          { name: "Count", nick: "N", guid: gid(705), valueXml: intItem("Value", 8) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(706) }],
      }),
    ]);
  }

  it("reads the document name and nested Bounds item from real GHX", () => {
    const result = parseGhxString(megaFixture());
    expect(result.graph.name).toBe("Transform Study");
    expect(byId(result, MOVE)?.position).toEqual([200, 100]);
  });

  it("maps Move and wires Geometry + Vector onto geometry/offset", () => {
    const result = parseGhxString(megaFixture());
    const move = byId(result, MOVE);
    expect(move?.kind).toBe("transform.move");
    expect(wireTo(result, MOVE, "geometry")?.from_node).toBe(BOX);
    const offsetWire = wireTo(result, MOVE, "offset");
    expect(offsetWire?.from_node).toBe(VEC_PARAM);
    expect(offsetWire?.from_pin).toBe("vec");
    expect(result.unmappedCount).toBe(0);
  });

  it("maps Rotate onto rotate_axis with the plane decomposed to origin+axis", () => {
    const result = parseGhxString(megaFixture());
    const rotate = byId(result, ROTATE);
    expect(rotate?.kind).toBe("transform.rotate_axis");
    expect(numParam(rotate, "angle_deg")).toBeCloseTo(90, 6);
    expect(rotate?.params.origin).toEqual(vecPin(1, 2, 3));
    // Plane normal was +Y in the fixture; the axis must be that, not the
    // catalog default +Z.
    expect(rotate?.params.axis).toEqual(vecPin(0, 1, 0));
    expect(wireTo(result, ROTATE, "geometry")?.from_node).toBe(BOX);
  });

  it("maps Scale with the uniform factor replicated onto the Vec3 factor pin", () => {
    const result = parseGhxString(megaFixture());
    const scale = byId(result, SCALE);
    expect(scale?.kind).toBe("transform.scale");
    expect(scale?.params.factor).toEqual(vecPin(2.5, 2.5, 2.5));
    expect(scale?.params.center).toEqual(vecPin(1, 0, 0));
    expect(wireTo(result, SCALE, "geometry")?.from_node).toBe(BOX);
  });

  it("maps Twist (Start/End at GH defaults) with radians converted to degrees", () => {
    const result = parseGhxString(megaFixture());
    const twist = byId(result, TWIST);
    expect(twist?.kind).toBe("transform.twist");
    expect(numParam(twist, "angle_deg")).toBeCloseTo(180, 6);
    expect(wireTo(result, TWIST, "geometry")?.from_node).toBe(BOX);
  });

  it("maps Linear Array onto count+step", () => {
    const result = parseGhxString(megaFixture());
    const linear = byId(result, LINEAR);
    expect(linear?.kind).toBe("transform.linear_array");
    expect(numParam(linear, "count")).toBe(5);
    expect(linear?.params.step).toEqual(vecPin(3, 0, 0));
  });

  it("maps Polar Array (default Z axis) onto count+center+total_angle_deg", () => {
    const result = parseGhxString(megaFixture());
    const polar = byId(result, POLAR);
    expect(polar?.kind).toBe("transform.polar_array");
    expect(numParam(polar, "count")).toBe(8);
    expect(polar?.params.center).toEqual(vecPin(1, 2, 0));
    expect(numParam(polar, "total_angle_deg")).toBeCloseTo(180, 6);
  });

  it("maps a baked Vector param on Move into the offset pin", () => {
    const move2 = gid(20);
    const result = parseGhxString(
      realGhx([
        boxChunk(0, BOX, BOX_OUT),
        objectChunk(1, {
          instanceGuid: move2,
          name: "Move",
          nick: "Move",
          inputs: [
            { name: "Geometry", nick: "G", guid: gid(801), sources: [BOX_OUT] },
            { name: "Vector", nick: "T", guid: gid(802), valueXml: vecItem("Value", [1, 2, 3]) },
          ],
          outputs: [{ name: "Geometry", nick: "G", guid: gid(803) }],
        }),
      ]),
    );
    const move = byId(result, move2);
    expect(move?.kind).toBe("transform.move");
    expect(move?.params.offset).toEqual(vecPin(1, 2, 3));
  });

  it("maps Scale NU's vector factor onto the Vec3 factor pin", () => {
    const scaleNu = gid(21);
    const result = parseGhxString(
      realGhx([
        boxChunk(0, BOX, BOX_OUT),
        objectChunk(1, {
          instanceGuid: scaleNu,
          name: "Scale NU",
          nick: "SNU",
          inputs: [
            { name: "Geometry", nick: "G", guid: gid(901), sources: [BOX_OUT] },
            { name: "Center", nick: "C", guid: gid(902), valueXml: vecItem("Value", [0, 0, 0]) },
            { name: "Factor", nick: "F", guid: gid(903), valueXml: vecItem("Value", [2, 3, 4]) },
          ],
          outputs: [{ name: "Geometry", nick: "G", guid: gid(904) }],
        }),
      ]),
    );
    const node = byId(result, scaleNu);
    expect(node?.kind).toBe("transform.scale");
    expect(node?.params.factor).toEqual(vecPin(2, 3, 4));
  });

  it("maps Mirror with the plane decomposed to origin+normal", () => {
    const mirror = gid(22);
    const result = parseGhxString(
      realGhx([
        boxChunk(0, BOX, BOX_OUT),
        objectChunk(1, {
          instanceGuid: mirror,
          name: "Mirror",
          nick: "Mirror",
          inputs: [
            { name: "Geometry", nick: "G", guid: gid(1001), sources: [BOX_OUT] },
            {
              name: "Plane",
              nick: "P",
              guid: gid(1002),
              valueXml: planeItem([5, 0, 0], [1, 0, 0]),
            },
          ],
          outputs: [{ name: "Geometry", nick: "G", guid: gid(1003) }],
        }),
      ]),
    );
    const node = byId(result, mirror);
    expect(node?.kind).toBe("transform.mirror");
    expect(node?.params.origin).toEqual(vecPin(5, 0, 0));
    expect(node?.params.normal).toEqual(vecPin(1, 0, 0));
    expect(wireTo(result, mirror, "geometry")?.from_node).toBe(BOX);
  });
});

describe("unsupported / incompatible transforms are reported, not substituted", () => {
  const TWIST_BAD = gid(31);
  const POLAR_BAD = gid(32);
  const ORIENT = gid(33);
  const ARRAY2D = gid(34);
  const TAPER = gid(35);
  const PLUGIN = gid(36);
  const ORIENT_ID_GUID = gid(777);

  function unsupportedFixture(): string {
    return realGhx([
      objectChunk(0, {
        instanceGuid: TWIST_BAD,
        name: "Twist",
        nick: "Twist",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(1101) },
          { name: "Angle", nick: "A", guid: gid(1102), valueXml: doubleItem("Value", 1) },
          { name: "Start", nick: "S", guid: gid(1103), valueXml: doubleItem("Value", 0.25) },
          { name: "End", nick: "E", guid: gid(1104) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(1105) }],
      }),
      objectChunk(1, {
        instanceGuid: POLAR_BAD,
        name: "Polar Array",
        nick: "Polar Array",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(1201) },
          { name: "Center", nick: "C", guid: gid(1202), valueXml: vecItem("Value", [0, 0, 0]) },
          { name: "Axis", nick: "Ax", guid: gid(1203), valueXml: vecItem("Value", [1, 0, 0]) },
          { name: "Angle", nick: "A", guid: gid(1204), valueXml: doubleItem("Value", 3) },
          { name: "Count", nick: "N", guid: gid(1205), valueXml: intItem("Value", 6) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(1206) }],
      }),
      objectChunk(2, {
        instanceGuid: ORIENT,
        name: "Orient",
        nick: "Orient",
        idGuid: ORIENT_ID_GUID,
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(1301) },
          { name: "Plane A", nick: "A", guid: gid(1302) },
          { name: "Plane B", nick: "B", guid: gid(1303) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(1304) }],
      }),
      objectChunk(3, {
        instanceGuid: ARRAY2D,
        name: "Array",
        nick: "Array",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(1401) },
          { name: "Vector X", nick: "X", guid: gid(1402), valueXml: vecItem("Value", [3, 0, 0]) },
          { name: "Vector Y", nick: "Y", guid: gid(1403), valueXml: vecItem("Value", [0, 3, 0]) },
          { name: "Count X", nick: "NX", guid: gid(1404), valueXml: intItem("Value", 4) },
          { name: "Count Y", nick: "NY", guid: gid(1405), valueXml: intItem("Value", 3) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(1406) }],
      }),
      objectChunk(4, {
        instanceGuid: TAPER,
        name: "Taper",
        nick: "Taper",
        inputs: [
          { name: "Geometry", nick: "G", guid: gid(1501) },
          { name: "Plane A", nick: "A", guid: gid(1502) },
          { name: "Plane B", nick: "B", guid: gid(1503) },
        ],
        outputs: [{ name: "Geometry", nick: "G", guid: gid(1504) }],
      }),
      objectChunk(5, {
        instanceGuid: PLUGIN,
        name: "CustomPluginThing",
        nick: "CPT",
        inputs: [{ name: "Geometry", nick: "G", guid: gid(1601) }],
        outputs: [{ name: "Result", nick: "R", guid: gid(1602) }],
        containerItemsXml: doubleItem("Factor", 2.5),
      }),
    ]);
  }

  it("preserves every incompatible transform as gh.unmapped with its identity", () => {
    const result = parseGhxString(unsupportedFixture());
    for (const id of [TWIST_BAD, POLAR_BAD, ORIENT, ARRAY2D, TAPER, PLUGIN]) {
      expect(byId(result, id)?.kind).toBe(GH_UNMAPPED_KIND);
    }
    expect(result.unmappedCount).toBe(6);
    expect(result.mappedCount).toBe(0);
    // No silent substitution with the look-alike catalog nodes.
    const kinds = result.graph.nodes.map((n) => n.kind);
    expect(kinds).not.toContain("transform.twist");
    expect(kinds).not.toContain("transform.polar_array");
    expect(kinds).not.toContain("transform.orient");
    expect(kinds).not.toContain("transform.linear_array");
    expect(kinds).not.toContain("transform.taper");
  });

  it("warnings name the component, its file identity, and the port mismatch", () => {
    const result = parseGhxString(unsupportedFixture());
    const warnFor = (needle: string) =>
      result.warnings.find((w) => w.includes(`'${needle}'`));
    expect(warnFor("Twist")).toContain("Start=0.25");
    expect(warnFor("Twist")).toContain(TWIST_BAD);
    expect(warnFor("Polar Array")).toContain("Axis (1,0,0)");
    const orientWarning = warnFor("Orient");
    expect(orientWarning).toContain(ORIENT);
    // The ID_Guid comes from the file itself; nothing was invented.
    expect(orientWarning).toContain(`ID_Guid=${ORIENT_ID_GUID}`);
    expect(warnFor("Array")).toContain(ARRAY2D);
    expect(warnFor("Taper")).toContain("planes");
    expect(warnFor("CustomPluginThing")).toContain(PLUGIN);
    for (const w of result.warnings.filter((x) => x.startsWith("Unmapped Grasshopper component"))) {
      expect(w).toContain("preserved as 'gh.unmapped'");
    }
  });
});

describe("missing components in real GHX", () => {
  it("keeps the mapped Move and warns about the unresolved wire source", () => {
    const missing = gid(424242);
    const move = gid(41);
    const result = parseGhxString(
      realGhx([
        objectChunk(0, {
          instanceGuid: move,
          name: "Move",
          nick: "Move",
          inputs: [
            { name: "Geometry", nick: "G", guid: gid(1701), sources: [missing] },
            { name: "Vector", nick: "T", guid: gid(1702), valueXml: vecItem("Value", [0, 0, 7]) },
          ],
          outputs: [{ name: "Geometry", nick: "G", guid: gid(1703) }],
        }),
      ]),
    );
    const node = byId(result, move);
    expect(node?.kind).toBe("transform.move");
    expect(node?.params.offset).toEqual(vecPin(0, 0, 7));
    expect(wireTo(result, move, "geometry")).toBeUndefined();
    expect(result.warnings.some((w) => w.includes("unresolved source") && w.includes(missing))).toBe(
      true,
    );
  });

  it("does not wire a Polar Array Axis onto the catalog center pin by position", () => {
    // GH PolarArray port order is Geometry, Center, Axis, Angle, Count;
    // catalog polar_array order is geometry, count, center,
    // total_angle_deg, axis. The imported source here is a Box, not a vector,
    // and the GH compatibility gate must not reinterpret it by position.
    const polar = gid(42);
    const result = parseGhxString(
      realGhx([
        boxChunk(0, gid(43), gid(44)),
        objectChunk(1, {
          instanceGuid: polar,
          name: "Polar Array",
          nick: "Polar Array",
          inputs: [
            { name: "Geometry", nick: "G", guid: gid(1801), sources: [gid(44)] },
            { name: "Center", nick: "C", guid: gid(1802), valueXml: vecItem("Value", [0, 0, 0]) },
            { name: "Axis", nick: "Ax", guid: gid(1803), sources: [gid(44)] },
            { name: "Angle", nick: "A", guid: gid(1804), valueXml: doubleItem("Value", 3) },
            { name: "Count", nick: "N", guid: gid(1805), valueXml: intItem("Value", 6) },
          ],
          outputs: [{ name: "Geometry", nick: "G", guid: gid(1806) }],
        }),
      ]),
    );
    const node = byId(result, polar);
    expect(node?.kind).toBe(GH_UNMAPPED_KIND);
    expect(
      result.graph.wires.some((w) => w.to_node === polar && w.to_pin === "center"),
    ).toBe(false);
    expect(result.warnings.some((w) => w.includes("Polar Array") && w.includes("Axis"))).toBe(
      true,
    );
  });
});

describe("wired Plane/Axis inputs on Rotate/RotateZ/Mirror are rejected, not silently defaulted", () => {
  const SOURCE_NODE = gid(2001);
  const SOURCE_OUT = gid(2002);
  const BOX_OUT = gid(2004);

  function transformGhx(
    component: "Rotate" | "Mirror" | "RotateZ",
    port: "Plane" | "Axis",
    wired = true,
  ): { id: string; ghx: string } {
    const id = gid(component === "Rotate" ? 61 : component === "Mirror" ? 62 : 63);
    const isPlane = port === "Plane";
    const componentName =
      component === "Rotate" && !isPlane ? "Rotate Axis" : component;
    return {
      id,
      ghx: realGhx([
        boxChunk(0, gid(2003), BOX_OUT),
        objectChunk(1, {
          instanceGuid: SOURCE_NODE,
          name: isPlane ? "Plane" : "Line",
          nick: isPlane ? "Plane" : "Line",
          outputs: [
            {
              name: isPlane ? "Plane" : "Line",
              nick: isPlane ? "P" : "L",
              guid: SOURCE_OUT,
            },
          ],
        }),
        objectChunk(2, {
          instanceGuid: id,
          name: componentName,
          nick: componentName,
          inputs: [
            { name: "Geometry", nick: "G", guid: gid(2101), sources: [BOX_OUT] },
            isPlane
              ? {
                  name: "Plane",
                  nick: "P",
                  guid: gid(2102),
                  ...(wired
                    ? { sources: [SOURCE_OUT] }
                    : { valueXml: planeItem([1, 2, 3], [0, 1, 0]) }),
                }
              : { name: "Axis", nick: "Ax", guid: gid(2102), sources: [SOURCE_OUT] },
            ...(component !== "Mirror"
              ? [
                  {
                    name: "Angle",
                    nick: "A",
                    guid: gid(2103),
                    valueXml: doubleItem("Value", 1),
                  },
                ]
              : []),
          ],
          outputs: [{ name: "Geometry", nick: "G", guid: gid(2104) }],
        }),
      ]),
    };
  }

  for (const testCase of [
    { component: "Rotate", port: "Plane", bannedKind: "transform.rotate_axis" },
    { component: "Rotate", port: "Axis", bannedKind: "transform.rotate_axis" },
    // Regression: RotateZ with a Plane/Axis port used to short-circuit to
    // rotate_axis, bypassing the wired-input guard below.
    { component: "RotateZ", port: "Plane", bannedKind: "transform.rotate_axis" },
    { component: "RotateZ", port: "Axis", bannedKind: "transform.rotate_axis" },
    { component: "Mirror", port: "Plane", bannedKind: "transform.mirror" },
    { component: "Mirror", port: "Axis", bannedKind: "transform.mirror" },
  ] as const) {
    it(`rejects ${testCase.component} with a wired ${testCase.port} input instead of using the default axis/plane`, () => {
      const { id, ghx } = transformGhx(testCase.component, testCase.port);
      const result = parseGhxString(ghx);
      expect(byId(result, id)?.kind).toBe(GH_UNMAPPED_KIND);
      expect(result.graph.nodes.map((n) => n.kind)).not.toContain(testCase.bannedKind);
      expect(
        result.warnings.some(
          (w) =>
            w.includes(testCase.component) &&
            w.includes(id) &&
            w.includes(testCase.port) &&
            /wired/i.test(w) &&
            /default/i.test(w),
        ),
      ).toBe(true);
    });
  }

  it("still maps unwired (baked) Plane inputs on Rotate, RotateZ and Mirror", () => {
    for (const [component, pin] of [
      ["Rotate", "axis"],
      ["RotateZ", "axis"],
      ["Mirror", "normal"],
    ] as const) {
      const { id, ghx } = transformGhx(component, "Plane", false);
      const result = parseGhxString(ghx);
      const node = byId(result, id);
      expect(node?.kind).toBe(
        component === "Mirror" ? "transform.mirror" : "transform.rotate_axis",
      );
      expect(node?.params.origin).toEqual(vecPin(1, 2, 3));
      expect(node?.params[pin]).toEqual(vecPin(0, 1, 0));
    }
  });
});
