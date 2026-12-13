import { describe, expect, it } from "vitest";
import { selectSubDFaceLoop } from "./subdFaceLoop";

const cage = (faces:number[][]) => ({
  vertices:Array.from({length:20}, (_,i):[number,number,number]=>[i*i,i%4,-i]),
  faces,
});
const grid = cage([0,1,2,4,5,6,8,9,10].map(i=>[i,i+1,i+5,i+4]));

describe("SelFaceLoop from one authored shared edge",()=>{
  it("crosses opposing edges, never neighboring columns, and preserves input",()=>{
    const original=JSON.stringify(grid);
    const r=selectSubDFaceLoop(grid,[5,6]);
    expect(r).toMatchObject({ok:true,closed:false,faces:[7,4,1],seedIndex:2,stops:["boundary","boundary"]});
    if (!r.ok) throw Error(r.error);
    expect(r.edges[r.seedIndex]).toEqual([5,6]);
    expect(selectSubDFaceLoop(grid,[6,5])).toMatchObject({faces:[7,4,1]});
    expect(selectSubDFaceLoop(grid,[5,9])).toMatchObject({faces:[5,4,3]});
    expect(JSON.stringify(grid)).toBe(original);
  });
  it("closes a cylinder exactly once and keeps each side of the seed",()=>{
    const tube = cage([[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]]);
    expect(selectSubDFaceLoop(tube,[0,4])).toMatchObject({
      ok:true,closed:true,seedIndex:0,faces:[0,1,2,3],stops:[],
    });
  });
  it("continues past vertex poles on a box: the opposite quad edge remains unique",()=>{
    const box=cage([[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7],[3,2,1,0],[4,5,6,7]]);
    expect(selectSubDFaceLoop(box,[0,4])).toMatchObject({closed:true,faces:[0,1,2,3]});
  });
  it("stops before an extraordinary face; never seeds a cap or naked edge",()=>{
    const cap=cage([[0,1,3,2],[2,3,5,4],[4,5,6]]);
    expect(selectSubDFaceLoop(cap,[2,3])).toMatchObject({ok:true,faces:[1,0],stops:["non-quad","boundary"]});
    for(const e of [[4,5],[0,1],[0,3]] as const) expect(selectSubDFaceLoop(cap,e).ok).toBe(false);
  });
  it("rejects fan-out, folded strips and invalid face IDs",()=>{
    for(const faces of [
      [[0,1,3,2],[2,3,5,4],[3,2,6,7]],
      [[0,1,3,2],[2,3,1,0]],
      [[0,1,3,2],[2,3,5,40]],
      [[0,1,3,2],[2,3,1,4]],
    ]) expect(selectSubDFaceLoop(cage(faces),[2,3]).ok).toBe(false);
  });
});
