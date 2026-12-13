import { describe, expect, it } from "vitest";
import { bridgeSubDCages, type BridgeInput } from "./subdBridgeCages";

const joined = { segments: 1, join: true };
const ring = [[0,1],[2,1],[2,3],[3,0]] as const;
function sample(id: string, z: number, reverse = false): BridgeInput {
  return {
    id, edges: ring,
    cage: {
      name: id, layer: "Skin", color: [10,20,30], materialId: "titanium",
      smooth: true, level: 1,
      vertices: [[0,0,z],[2,0,z],[2,2,z],[0,2,z]],
      faces: reverse ? [[3,2,1,0]] : [[0,1,2,3]],
      creases: [[0,1]],
    },
  };
}

describe("Bridge across two SubD objects", () => {
  it("joins opposite oriented rings, keeps IDs deterministic, preserves tags and independent copies", () => {
    const a = sample("a",0,true), b = sample("b",1);
    const result = bridgeSubDCages(a,b,joined);
    expect(result.replaceId).toBe("a");
    expect(result.removeIds).toEqual(["b"]);
    expect(result.faceIds).toEqual([2,3,4,5]);
    expect(result.firstMap).toEqual({vertices:[0,1,2,3], faces:[0]});
    expect(result.secondMap).toEqual({vertices:[4,5,6,7], faces:[1]});
    expect(result.cage.materialId).toBe("titanium");
    expect(result.cage.creases).toEqual([[0,1],[4,5]]);
    expect(result.cage.faces[2]).toEqual([0,1,5,4]);
    const directed = result.cage.faces.flatMap(f => f.map((v,i) => [v,f[(i+1)%f.length]]));
    for (const [v,w] of directed) expect(directed.filter(([x,y]) => x===w && y===v)).toHaveLength(1);
    result.cage.vertices[4][0] = 80;
    result.cage.faces[0][0] = 17;
    result.cage.creases![1][0] = 2;
    expect(a).toEqual(sample("a",0,true));
    expect(b).toEqual(sample("b",1));
  });

  it("aligns like-wound sheets without flipping a disconnected island, remaps endpoint sharpness", () => {
    const a = sample("a",0), b = sample("b",2);
    a.edges = b.edges = [[0,1]];
    b.cage.vertices.push([4,0,2],[4,2,2],[10,0,0],[11,0,0],[10,1,0]);
    b.cage.faces.push([1,4,5,2],[6,7,8]);
    b.cage.softCreases = [[2,1,.5,3]];
    const out = bridgeSubDCages(a,b,joined);
    expect(out.cage.faces[1]).toEqual([7,6,5,4]);
    expect(out.cage.faces[2]).toEqual([6,9,8,5]);
    expect(out.cage.faces[3]).toEqual([10,11,12]);
    expect(out.cage.softCreases).toEqual([[6,5,.5,3]]);
    expect(out.cage.faces[4]).toEqual([4,5,1,0]);
    expect(b.cage.faces[0]).toEqual([0,1,2,3]);
  });

  it("Join=No emits only the compact independent strip, no source IDs consumed", () => {
    const a = sample("a",0,true), b = sample("b",3);
    b.cage.materialId = "glass";
    a.edges = [[2,1]]; b.edges = [[1,2]];
    const out = bridgeSubDCages(a,b,{segments:1,join:false});
    expect(out.replaceId).toBeNull();
    expect(out.removeIds).toEqual([]);
    expect(out.cage.faces).toHaveLength(1);
    expect(out.cage.vertices).toHaveLength(4);
    expect(out.faceIds).toEqual([0]);
    expect(out.cage.creases).toBeUndefined();
    expect(out.cage.softCreases).toBeUndefined();
    for (const [input,map] of [[a,out.firstMap],[b,out.secondMap]] as const) {
      expect(map.faces).toEqual([-1]);
      for (const i of [0,3]) expect(map.vertices[i]).toBe(-1);
      for (const i of [1,2]) expect(out.cage.vertices[map.vertices[i]]).toEqual(input.cage.vertices[i]);
    }
    expect(a.cage.faces).toHaveLength(1);
    expect(b.cage.materialId).toBe("glass");
  });

  it("changes only the two joined rims when Crease is explicit", () => {
    const a = sample("a",0,true), b = sample("b",1);
    expect(bridgeSubDCages(a,b,{...joined,crease:true}).cage.creases).toHaveLength(8);
    a.edges = b.edges = [[0,1]];
    a.cage.creases!.push([1,2]);
    expect(bridgeSubDCages(a,b,{...joined,crease:false}).cage.creases).toEqual([[1,2]]);
  });

  it("rejects bad local IDs before offsets can make them valid, unequal or malformed chains and unsafe options", () => {
    const a = sample("a",0,true), b = sample("b",1);
    const initial = JSON.stringify([a,b]);
    expect(() => bridgeSubDCages(a,a,joined)).toThrow();
    expect(() => bridgeSubDCages({...a,edges:[[4,5]]},{...b,edges:[[0,1]]},joined)).toThrow();
    expect(() => bridgeSubDCages(a,{...b,edges:[[-1,0],[0,1],[1,2],[2,-1]]},joined)).toThrow();
    expect(() => bridgeSubDCages(a,{...b,edges:[[0,1]]},joined)).toThrow();
    expect(() => bridgeSubDCages(a,{...b,edges:[[0,1],[2,3],[1,2],[3,0]]},joined)).toThrow();
    expect(() => bridgeSubDCages(a,{...b,cage:{...b.cage,materialId:"glass"}},joined)).toThrow(/material/i);
    expect(() => bridgeSubDCages(a,sample("b",0),joined)).toThrow();
    for (const o of [{...joined,segments:2},{...joined,straightness:0},{segments:1,join:false,crease:true}])
      expect(() => bridgeSubDCages(a,b,o)).toThrow();
    expect(JSON.stringify([a,b])).toBe(initial);
  });
});

describe("Bridge explicit Straightness=100", () => {
  it("shares intermediate rings and retains both rims, material and opposite half-edges", () => {
    const a = sample("a",0,true), b = sample("b",6);
    const initial = JSON.stringify([a,b]);
    const result = bridgeSubDCages(a,b,{segments:3,straightness:100,join:true,crease:true});
    const { cage,faceIds } = result;
    expect(cage.materialId).toBe("titanium");
    expect(cage.vertices.slice(0,8)).toEqual([...a.cage.vertices,...b.cage.vertices]);
    expect(cage.vertices).toHaveLength(16);
    expect(cage.creases).toHaveLength(8);
    expect(cage.creases!.flat().every(i=>i < 8)).toBe(true);
    expect(cage.faces).toHaveLength(14);
    expect(faceIds).toEqual(Array.from({length:12},(_,i)=>i+2));
    expect(result.secondMap).toEqual({vertices:[4,5,6,7],faces:[1]});
    for (const z of [2,4]) {
      expect(cage.vertices.filter(p=>p[2]===z)).toHaveLength(4);
      for (const [x,y] of a.cage.vertices) expect(cage.vertices).toContainEqual([x,y,z]);
    }
    const directed = cage.faces.flatMap(f => f.map((v,i) => [v,f[(i+1)%f.length]]));
    for (const [v,w] of directed) expect(directed.filter(([x,y]) => x===w && y===v)).toHaveLength(1);
    expect(JSON.stringify([a,b])).toBe(initial);
  });

  it("builds compact detached open strips with reversed winding and nonparallel rails", () => {
    const a = sample("a",0), b = sample("b",4);
    a.edges = b.edges = [[0,1],[1,2]];
    b.cage.materialId = "glass";
    b.cage.vertices[1] = [4,0,4];
    b.cage.vertices[2] = [4,2,4];
    const result = bridgeSubDCages(a,b,{segments:4,straightness:100,join:false});
    expect(result.replaceId).toBeNull();
    expect(result.removeIds).toEqual([]);
    expect(result.cage.materialId).toBe("titanium");
    expect(result.cage.vertices).toHaveLength(15);
    expect(result.cage.faces).toHaveLength(8);
    expect(result.cage.faces.flat().every(i=>i>=0 && i<15)).toBe(true);
    expect(result.cage.creases).toBeUndefined();
    for (const z of [1,2,3]) expect(result.cage.vertices).toContainEqual([2+z*.5,0,z]);
    for (const [input,map] of [[a,result.firstMap],[b,result.secondMap]] as const) {
      expect(map.vertices[3]).toBe(-1);
      for (const i of [0,1,2]) expect(result.cage.vertices[map.vertices[i]]).toEqual(input.cage.vertices[i]);
    }
  });

  it("preserves finite authored edge weights and keeps straight connectors smooth", () => {
    const a = sample("a",0,true), b = sample("b",4);
    a.edges = b.edges = [[0,1]];
    b.cage.vertices.push([4,0,4],[4,2,4]);
    b.cage.faces.push([1,4,5,2]);
    b.cage.softCreases = [[2,1,.75,3]];
    const result = bridgeSubDCages(a,b,{segments:2,straightness:100,join:true});
    expect(result.cage.softCreases).toEqual([[6,5,.75,3]]);
    expect(result.cage.creases).toEqual([[0,1],[4,5]]);
    expect(result.cage.vertices).toHaveLength(12);
  });

  it("rejects unspecified or curved transitions, fractional and excessive segment counts", () => {
    const a=sample("a",0,true), b=sample("b",1);
    for (const segments of [0,-1,.5,NaN,Infinity,1025]) {
      expect(()=>bridgeSubDCages(a,b,{segments,join:true,straightness:100})).toThrow();
    }
    for (const straightness of [undefined,0,1,99,101,NaN,Infinity]) {
      expect(()=>bridgeSubDCages(a,b,{segments:2,join:true,straightness})).toThrow(/Straightness/);
    }
    expect(bridgeSubDCages(a,b,{...joined,straightness:100})).toEqual(bridgeSubDCages(a,b,joined));
  });
});
