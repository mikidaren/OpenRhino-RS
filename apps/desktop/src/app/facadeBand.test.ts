import { expect,it,vi } from "vitest";
import { facadeBandFromDrawing,facadeBandMesh } from "./facadeBand";
import { captureCadDrawingBatch,prepareDrawingExtrusion } from "./aiDrawingEvidence";
import { cadDocumentToScene,parseDxfText } from "../cad/tomoCad";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { triangleMetrics } from "../core/geometry/triangleMetrics";
import type { TriMeshData } from "../types/blueprint";
type R = [number,number,number,number,number];
const records: [string,R][]=[
  ["PLAN_X",[1000,0,9000,240,4200]],["ELEV",[1000,4200,9000,8400,0]],
  ["DATUM",[0,4200,300,8400,0]],
  ["AP_PLAN",[2500,20,4000,220,4200]],["AP_ELEV",[2500,5100,4000,6600,0]],
  ["AP_PLAN",[6000,20,7500,220,4200]],["AP_ELEV",[6000,5100,7500,6600,0]],
];
const fixture=(rows=records,scale?:number)=>{
  const body=rows.flatMap(([role,[l,b,r,t,z]],i)=>[
    0,"LWPOLYLINE",5,(i+1).toString(16),8,"TOMO_FACADE_V1_TEST_"+role,
    90,4,70,1,38,z,10,l,20,b,10,r,20,b,10,r,20,t,10,l,20,t,
  ]);
  const doc=parseDxfText([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    ...body,0,"ENDSEC",0,"EOF"].join("\n"));
  const options=scale ===undefined ? {}:{unitScaleOverride:scale};
  const res=cadDocumentToScene(doc,options),session={};
  const batch=captureCadDrawingBatch(session,"facade.dxf",doc,options,res);
  const live={session,revision:1,batch,registeredFacadeExperiment:true,sceneCurves:res.curves,curveIds:[res.curves[0]!.id!],unavailable:new Set<string>()};
  const publish=vi.fn((meshes:TriMeshData[])=>meshes.length===1);
  return {batch,live,publish,prepare:()=>prepareDrawingExtrusion("",()=>live,publish)};
};
it("derives and creates a closed 240 mm wall band and two true through-holes",()=>{
  const {batch,live,prepare,publish}=fixture();
  if(!batch) throw Error("missing batch");
  const p=facadeBandFromDrawing([...batch.profiles.values()],live.curveIds[0]!);
  if(!p.ok) throw Error(p.reason);
  expect(p.spec).toMatchObject({axis:"X", depth:[0,.24],u:[1,9],z:[4.2,8.4],holes:[[2.5,5.1000000000000005,4,6.6000000000000005],[6,5.1000000000000005,7.5,6.6000000000000005]]});
  const m=facadeBandMesh(p.spec,"test");
  expect(m).not.toBeNull();
  expect(hasClosedTriangleShell(m!)).toBe(true);
  expect(m!.edges).toHaveLength(72);
  expect(triangleMetrics(m!.positions,m!.indices).signedVolume).toBeCloseTo(6.984);
  const pp=prepare();
  if(pp.kind!=="facade") throw Error(pp.kind);
  expect(pp.holes).toHaveLength(2);
  expect(pp.sources).toHaveLength(7);
  expect(publish).not.toHaveBeenCalled();
  expect(pp.confirm()).toBe(true);
  expect(pp.confirm()).toBe(false);
  expect(publish).toHaveBeenCalledTimes(1);
});
it("cross-checks the DATUM, elevation run, units and independent opening widths; never falls back",()=>{
  for(const [i,replacement,eCode] of [
    [1,["ELEV",[0,4200,9000,8400,0]],"wall-span"],
    [2,["DATUM",[0,4200,300,8300,0]],"datums"],
    [3,["AP_PLAN",[2500,20,3980,220,4200]],"openings"],
  ] as const){
    const entries=records.map((r,j)=>j===i?structuredClone(replacement) as [string,R]:r);
    const {prepare,publish}=fixture(entries);
    expect(prepare()).toEqual({kind:"blocked",reason:"facade-evidence",facadeReason:eCode});
    expect(publish).not.toHaveBeenCalled();
  }
  expect(fixture(records,.001).prepare()).toEqual({kind:"blocked",reason:"units"});
});
it.each(["edit","lock","revision","replace","reselect","mutate"])("rejects %s of even a supporting imported source after preview",change=>{
  const {prepare,live,publish}=fixture();
  const p=prepare();
  if(p.kind!=="facade") throw Error(p.kind);
  if(change==="edit") live.sceneCurves[4]!.points[0]!.x+=.01;
  if(change==="lock") live.unavailable.add(live.sceneCurves[4]!.id!);
  if(change==="revision") live.revision++;
  if(change==="replace") live.batch=null;
  if(change==="reselect") live.curveIds=[...live.curveIds];
  if(change==="mutate") live.curveIds[0]=live.sceneCurves[1]!.id!;
  expect(p.confirm()).toBe(false);
  expect(publish).not.toHaveBeenCalled();
});

it("cannot silently drop an unread/unsupported evidence source on the same registered pilot key",()=>{
  const {batch,live,prepare}=fixture();
  if(!batch) throw Error("missing batch");
  live.batch={...batch,facadeEvidenceCounts:new Map([["TEST",8]])};
  expect(prepare()).toEqual({kind:"blocked",reason:"facade-evidence",facadeReason:"source"});
});

it("does not grant geometry authority to conventionally named DXF layers unless the local experiment is enabled",()=>{
  const {live,publish,prepare}=fixture();
  live.registeredFacadeExperiment=false;
  expect(prepare()).toEqual({kind:"blocked",reason:"component-bounds"});
  expect(publish).not.toHaveBeenCalled();
});
