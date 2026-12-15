import { expect, it } from "vitest";
import { stageRetainedDxfImport } from "./stageRetainedDxfImport";
import { readRetainedDxfAssets } from "./retainedDxfArchive";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";
import { retainedReferenceBounds } from "./retainedDxfLines";
type Row=(string|number)[];
const segment=(layer:string,x=0):Row=>[0,"LINE",8,layer,10,x,20,0,11,x+2,21,0];
const layer=(name:string,flags=0,aci=7):Row=>[0,"LAYER",2,name,70,flags,62,aci,6,"CONTINUOUS"];
const block=(name:string,members:Row):Row=>[0,"BLOCK",2,name,10,0,20,0,30,0,...members,0,"ENDBLK"];
const placed=(definition:string,layer:string,x:number,y:number,z:number):Row=>[0,"INSERT",2,definition,8,layer,10,x,20,y,30,z];
const source=(definitions:Row,roots:Row,layers:Row):string=>
  [0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1032",9,"$INSUNITS",70,6,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",70,6,...layer("0"),...layers,0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",...definitions,0,"ENDSEC",0,"SECTION",2,"ENTITIES",...roots,0,"ENDSEC",0,"EOF",""].join("\n");

it("Doors-only project contains 1,080 actual kept occurrences and no desk / seat payload or labels",()=>{
  const roots:Row=[];
  for(let floor=0;floor<12;floor++) for(let row=0;row<18;row++) for(let col=0;col<24;col++) {
    const name=col%5===0?"Doors":col%2?"Desks":"Seats";
    roots.push(...placed(name,name,40000+col*3.6,50000+floor*72+row*3.8,floor*3.4));
  }
  const definitions=[...block("Doors",[...segment("0"),...segment("0",2),...segment("0",4)]),
    ...block("Desks",segment("0",15.125)),...block("Seats",segment("0",16.625))];
  const result=stageRetainedDxfImport(source(definitions,roots,
    [...layer("Doors"),...layer("Desks"),...layer("Seats")]),{includeLayers:["Doors"]});
  expect(result.kind).toBe("ready");
  if (result.kind!=="ready") throw Error(result.detail);
  expect(result.report.retainedPlacements).toBe(1_080);
  const ref=result.reference;
  expect(ref.definitions.map(d=>d.name)).toEqual(["Doors"]);
  expect(ref.layers.map(l=>l.name)).toEqual(["0","Doors"]);
  expect(ref.placements[0].sourceOrdinal).toBe(0);
  expect(ref.placements[ref.placements.length-1].sourceOrdinal).toBe(5_180);
  expect(ref.placements[ref.placements.length-1].affine[7]).toBe(37.4);
  expect(result.editable.layers).toHaveLength(0);
  const authority=readRetainedDxfAssets([{id:"dxfref-doors",name:"Doors only",reference:ref}]);
  const json=serializeOpenRhinoProjectStrict({cadLineReferences:authority});
  expect(json).not.toMatch(/Desks|Seats|15\.125|16\.625/);
  const opened=deserializeOpenRhinoProject(json);
  expect(opened.ok).toBe(true);
  if (!opened.ok) throw Error(opened.error);
  expect(opened.project.cadLineReferences?.[0].reference.placements).toHaveLength(1_080);
  expect(retainedReferenceBounds(opened.project.cadLineReferences![0].reference)).toEqual(result.bounds);
},10_000);

it("specializes shared definitions by effective layer; named children survive excluded, but not hidden/frozen owners",()=>{
  const definitions=[...block("Named",segment("0",10)),...block("Shared",[
    ...segment("0",0),...segment("SecretLeaf",30),...placed("Named","Glass",0,0,2)])];
  const roots=[...placed("Shared","Public",20,30,1),...placed("Shared","SecretOwner",100,30,1),
    ...placed("Shared","HiddenOwner",200,30,1),...placed("Shared","FrozenOwner",300,30,1)];
  const layers=[...layer("Public"),...layer("SecretOwner"),...layer("Glass"),...layer("SecretLeaf"),
    ...layer("HiddenOwner",0,-7),...layer("FrozenOwner",1)];
  const result=stageRetainedDxfImport(source(definitions,roots,layers),{includeLayers:["Public","Glass","HiddenOwner","FrozenOwner"]});
  expect(result.kind).toBe("ready");
  if (result.kind!=="ready") throw Error(result.detail);
  const ref=result.reference;
  expect(ref.placements.map(p=>p.sourceOrdinal)).toEqual([0,1]);
  expect(ref.placements[0].definition).not.toBe(ref.placements[1].definition);
  expect(ref.definitions).toHaveLength(3);
  expect(retainedReferenceBounds(ref,0)).toEqual({min:[20,30,1],max:[32,30,3]});
  expect(retainedReferenceBounds(ref,1)).toEqual({min:[110,30,3],max:[112,30,3]});
  expect(JSON.stringify(ref)).not.toMatch(/Secret|HiddenOwner|FrozenOwner/);
  expect(()=>readRetainedDxfAssets([{id:"dxfref-test",name:"bad mask",reference:{...ref,includeLayers:[1]}}])).toThrow(/pruned/i);
  expect(()=>readRetainedDxfAssets([{id:"dxfref-test",name:"unrelated layer",reference:{
    ...ref,layers:[...ref.layers,{name:"unused",color:[255,255,255],hidden:false,frozen:false,locked:false}],
  }}])).toThrow(/unreferenced/i);
});
