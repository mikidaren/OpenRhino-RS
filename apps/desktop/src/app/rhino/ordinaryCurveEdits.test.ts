import { formatMeasurement } from "../../core/measurement";
import { describe, expect, it, vi } from "vitest";
import { joinOpenLines, stageExplodedCurves, singleExtrudeProfile, readPreselectedLineLength } from "./ordinaryCurveEdits";
import type { CurveData, Vec3 } from "../../types/blueprint";

it("round-trips an ordinary open elbow through Explode and Join without moving or cloning its source record", () => {
  const original: CurveData = {id:"elbow", kind:"Polyline", closed:false, layer:"Imported",
    points:[{x:0,y:0,z:4.5},{x:4,y:0,z:4.5},{x:4,y:3,z:4.5}]};
  const before=structuredClone(original);
  let index=0;
  const pieces=stageExplodedCurves([original],[original.id],()=>`part:${++index}`,()=>"Line","Default");
  expect(pieces).toHaveLength(2);
  if(!pieces)throw Error("ordinary Explode did not stage a valid elbow");
  const result=joinOpenLines(pieces,pieces,pieces.map(piece=>piece.id));
  expect(result).toMatchObject({status:"ok",id:"part:1",curves:[{
    id:"part:1", kind:"Polyline", layer:"Imported", points:original.points, closed:false,
  }]});
  expect(original).toEqual(before);
  expect(pieces[0]?.points[0]).not.toBe(original.points[0]);
});

describe("ordinary Join", () => {
  const line = (id:string, ...xs:number[]):CurveData => ({
    id, layer:id, kind:xs.length===2?"Line":"Polyline", closed:false,
    points:xs.map(x=>({x,y:0,z:4.5})),
  });

  it("uses the first picked curve's identity and direction in all four orientations", () => {
    for (const flip of [false,true]) for (const reverse of [false,true]) {
      const a = flip ? line("a",2,1,0) : line("a",0,1,2);
      const b = reverse ? line("b",3,2) : line("b",2,3);
      const ref = line("ref",20,21);
      const scene = [b,ref,a], before = structuredClone(scene);
      const result = joinOpenLines(scene,[b,a],["a","b"]);
      expect(result).toEqual({status:"ok",id:"a",curves:[ref,flip ? line("a",3,2,1,0) : line("a",0,1,2,3)]});
      expect(scene).toEqual(before);
    }
  });

  it("never bridges a horizontal or vertical gap, consumes ambiguous inputs or drops ownership", () => {
    const a = line("a",0,1,2);
    const test = (b:CurveData) => joinOpenLines([a,b],[a,b],["a","b"]).status;
    expect(test(line("b",2.001,3))).toBe("gap");
    const b = line("b",2,3);
    b.points[0].z += .001;
    expect(test(b)).toBe("gap");
    expect(test(line("b",2,0))).toBe("unsupported");
    expect(test({...line("b",2,3),closed:true})).toBe("unsupported");
    expect(test({...line("b",2,3),kind:"Arc"})).toBe("unsupported");
    expect(test(line("a",2,3))).toBe("unsupported");
    expect(joinOpenLines([a,b],[a],["a","b"]).status).toBe("unsupported");
  });
});

describe("ordinary Explode", () => {
  const point = (x: number, y = 0, z = 0): Vec3 => ({x,y,z});
  const elbow: CurveData = {id:"elbow", kind:"Polyline", closed:false,
    layer:"Input", color:[23,76,151], points:[point(0),point(4),point(4,3)]};
  const stage = (curves: CurveData[], next = () => "segment") =>
    stageExplodedCurves(curves,["segment","other"],next,()=>"Line","Default");

  it("keeps ordered endpoints, layer and color, and allocates fresh distinct IDs",()=>{
    const pieces=stage([elbow]);
    expect(pieces?.map(x=>x.id)).toEqual(["segment_1","segment_2"]);
    expect(pieces?.map(x=>x.points)).toEqual([[point(0),point(4)],[point(4),point(4,3)]]);
    expect(pieces?.map(x=>[x.layer,x.color,x.kind])).toEqual([
      ["Input",[23,76,151],"Line"],["Input",[23,76,151],"Line"],
    ]);
    expect(pieces?.[0]?.points[0]).not.toBe(elbow.points[0]);
  });

  it("keeps the closing edge exactly once when the saved ring repeats its start",()=>{
    const pieces=stage([{...elbow,closed:true,points:[...elbow.points,point(0)]}]);
    expect(pieces?.map(x=>x.points)).toEqual([
      [point(0),point(4)],[point(4),point(4,3)],[point(4,3),point(0)],
    ]);
  });

  it("refuses the entire selection before allocating IDs on unsupported or invalid input",()=>{
    const next=vi.fn(()=> "segment");
    for(const invalid of [
      {...elbow,kind:"Circle" as const},
      {...elbow,kind:"Arc" as const},
      {...elbow,kind:"Line" as const},
      {...elbow,points:[point(0)]},
      {...elbow,points:[point(0),point(NaN)]},
      {...elbow,points:[point(0),point(0),point(1)]},
      {...elbow,closed:true,points:[...elbow.points,point(0),point(0)]},
    ]) expect(stage([elbow,invalid],next)).toBeNull();
    expect(next).not.toHaveBeenCalled();
  });
});

describe("single selected curve admission and measurement", () => {
  const line: CurveData = {
    id: "line", name: "Shortest path", kind: "Line", closed: false,
    points: [{ x: 0.1, y: 0, z: 0 }, { x: 0.104, y: 0, z: 0 }],
  };
  const use = (source: CurveData) => readPreselectedLineLength(["line"], false, () => [source]);

  it("reads exact represented 3D line geometry in current linear units without rounding tiny lengths away", () => {
    const result = use(line);
    expect(result.kind).toBe("measured");
    if (result.kind !== "measured") throw Error("Expected a measurement.");
    expect(result.name).toBe("Shortest path");
    expect(formatMeasurement(result.metres, 1, "mm")).toBe("4 mm");
    expect(formatMeasurement(result.metres, 1, "ft")).toBe("0.0131233595801 ft");
    expect(use({ ...line, name: undefined, points: [{ x: 0, y: 0, z: 0 }, { x: 3, y: 0, z: 4 }] }))
      .toEqual({ kind: "measured", name: "Line", metres: 5 });
  });

  it("never reads a scene fallback or measures stale, ambiguous and protected picks", () => {
    const rejectProbe = () => { throw Error("Empty or mixed input must not query geometry."); };
    expect(readPreselectedLineLength([], false, rejectProbe)).toEqual({ kind: "preselect" });
    expect(readPreselectedLineLength(["line"], true, rejectProbe)).toEqual({ kind: "preselect" });
    expect(readPreselectedLineLength(["line", "other"], false, rejectProbe)).toEqual({ kind: "preselect" });
    expect(readPreselectedLineLength(["stale"], false, () => [line])).toEqual({ kind: "unavailable" });
    expect(readPreselectedLineLength(["line"], false, () => [])).toEqual({ kind: "unavailable" });
    expect(readPreselectedLineLength(["line"], false, () => [line, line])).toEqual({ kind: "unavailable" });
  });

  it("rejects curved, closed, malformed, degenerate or non-finite geometry", () => {
    const invalid: CurveData[] = [
      { ...line, kind: "Arc" },
      { ...line, kind: "Polyline" },
      { ...line, closed: true },
      { ...line, points: [...line.points, line.points[0]!] },
      { ...line, points: [line.points[0]!, line.points[0]!] },
      { ...line, points: [line.points[0]!, { x: Infinity, y: 0, z: 0 }] },
    ];
    for (const source of invalid) expect(use(source)).toEqual({ kind: "unsupported" });
  });

  it("requires one selected, resolved curve and no mesh for the single-profile dot",()=>{
    const a={id:"a"}, b={id:"b"};
    expect(singleExtrudeProfile(["a"],[],[a])).toBe(a);
    expect(singleExtrudeProfile(["a","b"],[],[a,b])).toBeUndefined();
    expect(singleExtrudeProfile(["a","b"],[],[a])).toBeUndefined();
    expect(singleExtrudeProfile(["a"],["box"],[a])).toBeUndefined();
    expect(singleExtrudeProfile(["a"],[],[b])).toBeUndefined();
    expect(singleExtrudeProfile(["a"],[],[])).toBeUndefined();
  });

  it("reports the same missing or ambiguous selected record for both consumers without reading another curve", () => {
    for (const [wanted, resolved] of [["missing", [line]], ["line", [line,line]]] as const) {
      expect(singleExtrudeProfile([wanted], [], resolved)).toBeUndefined();
      expect(readPreselectedLineLength([wanted], false, () => resolved)).toEqual({kind:"unavailable"});
    }
  });
});
