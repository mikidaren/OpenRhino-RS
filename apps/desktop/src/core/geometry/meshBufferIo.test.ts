import {expect,it} from "vitest";
import type {TriMeshData} from "../../types/blueprint";
import {addEdge,addTri,meshTriangles} from "./meshBufferIo";

const empty=():TriMeshData=>({id:"mesh",name:"synthetic",layer:"Default",color:[0,0,0],positions:[],normals:[],indices:[],edges:[]});

it("writes copied I/O buffers with stable winding and rejects degenerate faces",()=>{
  const mesh=empty(),a:[number,number,number]=[0,0,0],b:[number,number,number]=[1,0,0],c:[number,number,number]=[0,1,0];
  addTri(mesh,a,b,c);addEdge(mesh,a,b);
  addTri(mesh,a,b,a);addTri(mesh,[NaN,0,0],b,c);
  a[0]=3;b[0]=7;
  expect(mesh.positions).toEqual([[0,0,0],[1,0,0],[0,1,0]]);
  expect(mesh.edges).toEqual([[0,0,0],[1,0,0]]);
  expect(mesh.normals).toEqual([[0,0,1],[0,0,1],[0,0,1]]);
  expect(meshTriangles(mesh)).toEqual([[0,1,2]]);
});

it("enumerates unindexed triangles without dropping valid faces or inventing a partial face",()=>{
  const mesh=empty();
  mesh.positions=[[0,0,0],[1,0,0],[0,1,0],[10,0,0],[11,0,0],[10,1,0],[20,0,0]];
  expect(meshTriangles(mesh)).toEqual([[0,1,2],[3,4,5]]);
  mesh.indices=[2,0,1,5];
  expect(meshTriangles(mesh)).toEqual([[2,0,1]]);
});
