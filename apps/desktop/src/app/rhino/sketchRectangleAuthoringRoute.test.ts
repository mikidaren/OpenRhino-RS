import {expect,it} from "vitest";
import {readRetainedDxfAssets} from "../../cad/retainedDxfArchive";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../../core/projectIO";
import {deserializeSketchRectangleProject,serializeSketchRectangleProject} from "../../core/sketchRectangleProject";
import {ExactDocumentRegistry} from "./exactDocument";
import {canonicalPart} from "./prismPilot";
import type {CanonicalReply} from "../../api/canonicalKernel";
import type {SubObjectSelection,TriMeshData,Vec3} from "../../types/blueprint";
import {WORLD_TOP_CPLANE} from "../../viewport/cplane";
import {DocumentStore} from "../documentStore";
import {createSketchRectangleDividerEditor} from "../sketchRectangleDividerEdit";
import {createSketchRectanglePicker} from "./sketchRectanglePicker";
import {createSketchRectangleCPlaneRef} from "./sketchRectanglePlaneBirth";
import {createSketchRectanglePullEnrollment} from "./sketchRectanglePullEnrollment";
import {reserveSketchRectangleTicket,routeSketchRectangleAuthoring} from "./sketchRectangleAuthoringRoute";
import witness from "./sketchRectangleExactPullWitness.json";

const [x0,x1,y0,y1]=[1.0156880073683823,5.0171280156867155,.015688933341138522,3.017127714868593] as const;
const corners:Vec3[]=[{x:x0,y:y0,z:0},{x:x1,y:y0,z:0},{x:x1,y:y1,z:0},{x:x0,y:y1,z:0}];
const evidence=witness as unknown as Extract<CanonicalReply,{ok:true}>;
const style={id:"sheet",name:"Rectangle",layer:"Default",color:[190,190,190] as [number,number,number]};
const capture=()=>null,discard=()=>{},layers=[{name:"Default",color:style.color}];
function fixture(prefix="id"){
  const store=new DocumentStore<null>(),plane=createSketchRectangleCPlaneRef(WORLD_TOP_CPLANE);
  const birth=plane.begin(store.session,WORLD_TOP_CPLANE)!;
  let seq=0,requests=0;
  const generate=()=>`${prefix}-${seq++}`;
  const input={scene:store.getSnapshot(),session:store.session,birth,plane:plane.read(),hasExtras:false,corners,layer:style.layer,normal:[0,0,1]};
  let regionMints=0;
  const mint=()=>{
    let source:TriMeshData|undefined;
    const kind=routeSketchRectangleAuthoring(input,{
      explicitRegionPilot:false,region:()=>{regionMints++;return false;},
      ticket:retain=>source=store.createAuthoredRectangle(corners,style,generate,capture,discard,birth,retain),
    });
    expect(kind).toBe("ticket");expect(regionMints).toBe(0);return source!;
  };
  const view={};
  const editor=createSketchRectangleDividerEditor({store,capture,publish:discard,editable:()=>true,viewLease:()=>view,
    allocateId:generate,project: meshes=>({name:"Synthetic",savedAt:"",meshes,curves:[],layers})});
  const region=createSketchRectanglePicker({store,capture,publish:discard,profile:()=>"sketchup",editable:()=>true,
    busy:()=>false,adapter:()=>null,divider:()=>editor});
  const enroll=(reply:CanonicalReply)=>createSketchRectanglePullEnrollment({read:({source,face})=>({
    scene:store.getSnapshot(),session:store.session,revision:store.revision,marker:store.marker,
    ticket:store.authoredRectangle(source),plane:plane.read(),pick:face,normal:face.normal,hasAuthoringExtras:false,writable:true,
  }),allocateShell:()=>evidence.body.shell.id,solve:async()=>{requests++;return reply;},
    commit:patch=>store.commit(patch,capture,discard)});
  const hit=(source:TriMeshData)=>({source,face:{normal:[0,0,1]} as SubObjectSelection});
  return {input,store,mint,editor,region,enroll,hit,requests:()=>requests};
}
it("reserves exact ticket only for supported fresh untouched toolbar rectangles; P succeeds once or fails closed",async()=>{
  const f=fixture();
  expect(reserveSketchRectangleTicket(f.input)).toBe(true);
  expect(reserveSketchRectangleTicket({...f.input,birth:undefined})).toBe(false);
  expect(reserveSketchRectangleTicket({...f.input,hasExtras:true})).toBe(false);
  expect(reserveSketchRectangleTicket({...f.input,corners:corners.map(p=>({...p,z:.5}))})).toBe(false);
  let regionAttempts=0;
  expect(routeSketchRectangleAuthoring(f.input,{explicitRegionPilot:false,region:()=>{regionAttempts++;return true;},
    ticket:()=>undefined})).toBe("refused");
  expect(regionAttempts).toBe(0);
  expect(routeSketchRectangleAuthoring(f.input,{explicitRegionPilot:true,region:()=>{regionAttempts++;return true;},
    ticket:()=>undefined})).toBe("region");
  expect(regionAttempts).toBe(1);
  const flat=f.mint();
  expect(reserveSketchRectangleTicket({...f.input,scene:f.store.getSnapshot()})).toBe(false);
  expect(f.region(flat,0,"centerPull").kind).toBe("ordinary"); // region pilot on, but no region ownership.
  const failure=f.enroll({ok:false,unit:"m",protocolVersion:1,error:"synthetic solver failure"})(f.hit(flat),()=>true);
  if(failure.kind!=="exact")throw Error("Eligible flat must belong to exact P, including kernel refusal");
  const before=f.store.getSnapshot(),mark=f.store.marker;
  expect(await failure.lease.preview(.75)).toBeUndefined();
  expect(f.store.getSnapshot()).toBe(before);expect(f.store.marker).toBe(mark);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([flat]);
  const saved=serializeSketchRectangleProject({meshes:[flat],curves:[],layers},f.store.sketchRectangleSaveOwners());
  expect(JSON.parse(saved).schemaVersion).toBe(7);
  const pass=f.enroll(evidence)(f.hit(flat),()=>true);
  if(pass.kind!=="exact")throw Error("Expected exact claim");
  const shown=(await pass.lease.preview(.75))!;
  expect(pass.lease.markRendered(shown)).toBe(true);expect(await pass.lease.confirm(shown)).toBe(true);
  expect(f.store.getSnapshot().exactRegistry?.size).toBe(1);
  expect(f.store.sketchRectangleSaveOwners()).toHaveLength(0);
  expect(f.store.getSnapshot().sceneMeshes).toHaveLength(1);
  expect(f.store.getSnapshot().sceneMeshes[0]?.id).toBe(evidence.body.shell.id);
  expect(f.store.marker).toBe(mark+1);expect(f.requests()).toBe(2);
});
it("real certified SuperLine split transfers ownership and P edits only the picked child in one Undo",async()=>{
  const f=fixture();expect(reserveSketchRectangleTicket(f.input)).toBe(true);
  const sheet=f.mint(),ticket=f.store.authoredRectangle(sheet)!;
  const keys=ticket.owner.outer.boundary.edgeIds,x=x0+(x1-x0)/2;
  const a=f.editor.captureRim(sheet,{edgeId:keys[0]!,t:.5,point:[x,y0,0]})!,
    b=f.editor.captureRim(sheet,{edgeId:keys[2]!,t:.5,point:[x,y1,0]})!;
  expect(f.editor.splitAtClick(a,b)).toBe(true);
  const split=f.store.getSnapshot(),ids=split.sketchRectangleOwners[0]!.divider!.ids.newRegions;
  const source=split.sceneMeshes[0]!;
  expect(f.store.authoredRectangle(source)).toBeUndefined();
  expect(f.enroll(evidence)(f.hit(source),()=>true).kind).toBe("ordinary"); // this is not an exact-target failure
  const pick=f.region(source,0,"centerPull");
  if(pick.kind!=="editable")throw Error("The certified child must own the region P path");
  const receipt=pick.tool.preview(2)!;
  expect(pick.tool.markRendered(receipt)).toBe(true);
  const marker=f.store.marker;
  expect(pick.tool.confirm(receipt)).toBe(true);expect(pick.tool.confirm(receipt)).toBe(false);
  const after=f.store.getSnapshot(),mesh=after.sceneMeshes[0]!;
  const z=(t:number)=>mesh.indices.slice(t*3,t*3+3).map(i=>mesh.positions[i]![2]);
  expect(z(0)).toEqual([2,2,2]);expect(z(2)).toEqual([0,0,0]);
  expect(after.sketchRectangleOwners[0]!.divider!.ids.newRegions).toEqual(ids);
  expect(f.store.marker).toBe(marker+1);expect(f.requests()).toBe(0);
  expect(f.store.undo(capture,discard)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes[0]).toBe(source);
  expect(f.store.getSnapshot().sketchRectangleOwners[0]!.divider!.ids.newRegions).toEqual(ids);
});

it("reserved untouched exact R saves a durable v7 rim, never its exact birth, and cold L can split",()=>{
  const f=fixture(),flat=f.mint(),live=f.store.getSnapshot(),marker=f.store.marker;
  const owners=f.store.sketchRectangleSaveOwners();
  expect(live.sketchRectangleOwners).toHaveLength(0);
  expect(owners).toHaveLength(1);expect(owners[0]!.meshId).toBe(flat.id);
  const text=serializeSketchRectangleProject({meshes:[flat],curves:[],layers},owners);
  expect(JSON.parse(text).schemaVersion).toBe(7);
  expect(text).not.toContain('"birth"');expect(text).not.toContain('"session"');
  expect(f.store.getSnapshot()).toBe(live);expect(f.store.marker).toBe(marker);
  expect(f.store.authoredRectangle(flat)?.birth).toBe(f.input.birth);

  const opened=deserializeSketchRectangleProject(text);
  if(!opened.ok)throw Error(opened.error);
  const cold=fixture("cold"),store=cold.store;
  expect(store.commit({exactRegistry:null,sceneMeshes:opened.project.meshes,sceneCurves:[],
    sketchRectangleOwners:opened.owners},capture,discard,"replace")).toBe(true);
  const loaded=store.getSnapshot().sceneMeshes[0]!;
  expect(store.authoredRectangle(loaded)).toBeUndefined();
  expect(cold.enroll(evidence)(cold.hit(loaded),()=>true).kind).toBe("ordinary");
  const border=opened.owners[0]!.outer.boundary, x=x0+(x1-x0)/2;
  const a=cold.editor.captureRim(loaded,{edgeId:border.edgeIds[0]!,t:.5,point:[x,y0,0]})!,
    b=cold.editor.captureRim(loaded,{edgeId:border.edgeIds[2]!,t:.5,point:[x,y1,0]})!;
  expect(cold.editor.splitAtClick(a,b)).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners[0]?.divider).toBeDefined();
  expect(store.undo(capture,discard)).toBe(true);
  expect(store.getSnapshot().sceneMeshes[0]).toBe(loaded);
  expect(store.authoredRectangle(loaded)).toBeUndefined();expect(cold.requests()).toBe(0);
});

it("never recovers proof from ordinary v2, a replaced session, or a changed display",()=>{
  const f=fixture(),flat=f.mint();
  const raw=serializeTomo3DProjectStrict({meshes:[flat],curves:[],layers});
  const v2=deserializeTomo3DProject(raw);
  if(!v2.ok)throw Error(v2.error);
  expect(JSON.parse(raw).schemaVersion).toBe(2);
  const cold=fixture();
  expect(cold.store.commit({exactRegistry:null,sceneMeshes:v2.project.meshes,sceneCurves:[]},capture,discard,"replace")).toBe(true);
  expect(cold.store.sketchRectangleSaveOwners()).toHaveLength(0);
  expect(cold.store.authoredRectangle(cold.store.getSnapshot().sceneMeshes[0]!)).toBeUndefined();

  const copied=fixture();const live=copied.mint();
  expect(copied.store.commit({exactRegistry:null,sceneMeshes:[live],sceneCurves:[]},capture,discard,"replace")).toBe(true);
  expect(copied.store.sketchRectangleSaveOwners()).toHaveLength(0); // Even object identity across Open may not revive prior proof.
  expect(copied.store.authoredRectangle(live)).toBeUndefined();
  flat.positions[0]![0]+=.125;
  expect(()=>f.store.sketchRectangleSaveOwners()).toThrow("no longer matches");
});
it("marked untouched rim and the old v7 owner both reject a surviving-source v9/CAD attachment without writes",()=>{
  const f=fixture(),flat=f.mint(),peer=canonicalPart(evidence,"Default");
  const registry=ExactDocumentRegistry.fromMixed([peer.owner]);
  const refs=readRetainedDxfAssets([{id:"dxfref-1",name:"Ref.dxf",reference:{schema:"tomo.dxf-line-reference/1",unit:"m",
    layers:[{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
    definitions:[{name:"Footprint",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,2,1],closed:false}],children:[]}],
    placements:[{sourceOrdinal:2,definition:0,layer:0,affine:[1,0,0,1,40000,50000,1,3.4]}],includeLayers:null}}]);
  const wire=serializeSketchRectangleProject({meshes:[flat],curves:[],layers},f.store.sketchRectangleSaveOwners());
  const persistent=deserializeSketchRectangleProject(wire);
  if(!persistent.ok)throw Error(persistent.error);
  const old=fixture().store;
  expect(old.commit({exactRegistry:null,sceneMeshes:persistent.project.meshes,sceneCurves:[],
    sketchRectangleOwners:persistent.owners},capture,discard,"replace")).toBe(true);
  const forbid=(store:DocumentStore<null>)=>{
    const before=store.getSnapshot(),revision=store.revision,marker=store.marker;
    let writes=0;
    const exact={exactRegistry:registry,sceneMeshes:[...before.sceneMeshes,peer.mesh]};
    expect(store.commit(exact,capture,()=>{writes++;})).toBe(false);
    expect(store.commit({cadLineReferences:refs},capture,()=>{writes++;})).toBe(false);
    expect(store.getSnapshot()).toBe(before);
    expect(store.revision).toBe(revision);expect(store.marker).toBe(marker);expect(writes).toBe(0);
  };
  expect(f.store.rectangleSaveAttachmentIssue({cadLineReferences:refs},"record")).toMatch(/split rim/);
  forbid(f.store);forbid(old);
  expect(f.store.commit({exactRegistry:registry,sceneMeshes:[structuredClone(flat),peer.mesh]},capture,discard)).toBe(false);
  expect(f.store.undo(capture,discard)).toBe(true);expect(f.store.sketchRectangleSaveOwners()).toHaveLength(0);
  expect(f.store.redo(capture,discard)).toBe(true);expect(f.store.sketchRectangleSaveOwners()).toHaveLength(1);
  forbid(f.store); // Same-session history restored split proof, not a bypass through cloned meshes.
});

it("exact birth without a SuperLine-reserved route stays ordinary on Save",()=>{
  const f=fixture();
  const {birth}=f.input;
  const flat=f.store.createAuthoredRectangle(corners,style,(()=>{let n=0;return ()=>"ordinary"+n++;})(),capture,discard,birth)!;
  expect(f.store.authoredRectangle(flat)?.birth).toBe(birth);
  expect(f.store.sketchRectangleSaveOwners()).toHaveLength(0);
});
