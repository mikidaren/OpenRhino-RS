import { describe, expect, it } from "vitest";
import { selectSubDEdgeChain } from "./subdEdgeSelection";

type Edge = [number, number];
const fixture = (n: number, faces: number[][]) => ({
  vertices: Array.from({length:n}, (_,i): [number,number,number] => [i%4, Math.floor(i/4), (i*i)%7]),
  faces,
});
const grid = () => fixture(16, [0,1,2,4,5,6,8,9,10].map(i=>[i,i+1,i+5,i+4]));
const strip = () => fixture(12, Array.from({length:8}, (_,i)=>{
  const j = i%4 === 3 ? i-3 : i+1;
  return [i,j,j+4,i+4];
}));
const ids = (edges: Edge[]) => edges.map(([a,b]) => [Math.min(a,b),Math.max(a,b)].join(":")).sort();

describe("authored SubD edge selection", () => {
  it("extends through regular quad vertices in both directions without following coordinates", () => {
    const cage=grid(), original=JSON.stringify(cage);
    const r=selectSubDEdgeChain(cage,[5,6],"loop");
    expect(r).toMatchObject({ok:true, closed:false, seedIndex:1, edges:[[4,5],[5,6],[6,7]],stops:["boundary","boundary"]});
    expect(selectSubDEdgeChain(cage,[6,5],"loop")).toMatchObject({edges:[[7,6],[6,5],[5,4]]});
    expect(JSON.stringify(cage)).toBe(original);
  });
  it("uses the opposite edge per quad for a ring including both naked end edges", () => {
    const r=selectSubDEdgeChain(grid(),[5,6],"ring");
    if (!r.ok) throw Error(r.error);
    expect(ids(r.edges)).toEqual(ids([[1,2],[5,6],[9,10],[13,14]]));
    expect(r.edges[r.seedIndex]).toEqual([5,6]);
    expect(r.stops).toEqual(["boundary","boundary"]);
    expect(r.closed).toBe(false);
  });
  it("closes exactly once around a cylinder in either direction and preserves the seed", () => {
    for(const [mode,seed,want] of [
      ["loop",[4,5],[[4,5],[5,6],[6,7],[7,4]]],
      ["ring",[0,4],[[0,4],[1,5],[2,6],[3,7]]],
    ] as const){
      const r=selectSubDEdgeChain(strip(),seed,mode);
      if (!r.ok) throw Error(r.error);
      expect(r.closed).toBe(true); expect(r.stops).toEqual([]);
      expect(r.edges[r.seedIndex]).toEqual([...seed]);
      expect(ids(r.edges)).toEqual(ids(want.map(([a,b])=>[a,b])));
    }
  });
  it("walks a single naked boundary without jumping to another component or crossing the surface", () => {
    const r=selectSubDEdgeChain(strip(),[2,3],"loop");
    if (!r.ok) throw Error(r.error);
    expect(r.closed).toBe(true);
    expect(r.edges).toEqual([[2,3],[3,0],[0,1],[1,2]]);
  });
  it("stops an interior loop at extraordinary vertices and does not invent a branch", () => {
    const box=fixture(8,[[0,1,2,3],[4,7,6,5],[0,4,5,1],[1,5,6,2],[2,6,7,3],[3,7,4,0]]);
    expect(selectSubDEdgeChain(box,[0,1],"loop")).toMatchObject({
      ok:true,closed:false,edges:[[0,1]],stops:["pole","pole"],
    });
    const r=selectSubDEdgeChain(box,[0,1],"ring");
    if(!r.ok) throw Error(r.error);
    expect(r.closed).toBe(true);
    expect(ids(r.edges)).toEqual(ids([[0,1],[2,3],[4,5],[6,7]]));
  });
  it("ends the ring at a non-quad instead of following a diagonal", () => {
    const r=selectSubDEdgeChain(fixture(5,[[0,1,2,3],[2,1,4]]),[0,3],"ring");
    if(!r.ok) throw Error(r.error);
    expect(ids(r.edges)).toEqual(ids([[0,3],[1,2]]));
    expect([...r.stops].sort()).toEqual(["boundary","non-quad"]);
  });
  it("rejects diagonals, invalid cages and non-manifold seed or downstream edges", () => {
    expect(selectSubDEdgeChain(grid(),[0,5],"ring").ok).toBe(false);
    expect(selectSubDEdgeChain(fixture(3,[[0,1,3]]),[0,1],"loop").ok).toBe(false);
    expect(selectSubDEdgeChain(fixture(3,[[0,1,2,1]]),[0,1],"ring").ok).toBe(false);
    const fan=fixture(8,[[0,1,2,3],[2,1,4,5],[2,1,6,7]]);
    expect(selectSubDEdgeChain(fan,[2,1],"loop").ok).toBe(false);
    expect(selectSubDEdgeChain(fan,[0,3],"ring").ok).toBe(false);
  });
  it("rejects a bow-tie vertex instead of closing an unrelated boundary", () => {
    const split=fixture(7,[[0,1,2,3],[0,4,5,6]]);
    expect(selectSubDEdgeChain(split,[0,1],"loop").ok).toBe(false);
  });
});
