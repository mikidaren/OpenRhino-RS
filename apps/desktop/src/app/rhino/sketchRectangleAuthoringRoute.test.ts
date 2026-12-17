import {expect,it} from "vitest";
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
function fixture(){
  const store=new DocumentStore<null>(),plane=createSketchRectangleCPlaneRef(WORLD_TOP_CPLANE);
  const birth=plane.begin(store.session,WORLD_TOP_CPLANE)!;
  let seq=0,requests=0;
  const generate=()=>`id-${seq++}`;
  const input={scene:store.getSnapshot(),session:store.session,birth,plane:plane.read(),hasExtras:false,corners,layer:style.layer,normal:[0,0,1]};
  let regionMints=0;
  const mint=()=>{
    let source:TriMeshData|undefined;
    const kind=routeSketchRectangleAuthoring(input,{
      explicitRegionPilot:false,region:()=>{regionMints++;return false;},
      ticket:()=>source=store.createAuthoredRectangle(corners,style,generate,capture,discard,birth),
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
  const pass=f.enroll(evidence)(f.hit(flat),()=>true);
  if(pass.kind!=="exact")throw Error("Expected exact claim");
  const shown=(await pass.lease.preview(.75))!;
  expect(pass.lease.markRendered(shown)).toBe(true);expect(await pass.lease.confirm(shown)).toBe(true);
  expect(f.store.getSnapshot().exactRegistry?.size).toBe(1);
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
