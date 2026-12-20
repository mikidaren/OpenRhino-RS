import {parseWorkbenchMacroV2} from "../app/parseWorkbenchMacroV2";
import {describe,expect,it} from "vitest";
import {DocumentStore} from "../app/documentStore";
import {createExactAppSessionV2,executeExactAppCommandV2} from "../app/exactAppSessionV2";
import {resolveCommandInput} from "../rhino/commands";

const world={origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]};
const sheet={bodyId:"planar-sheet",frame:world,
  outer:[{type:"line",start:[-4,0],end:[4,0]},{type:"arc",center:[0,0],radius:4,startAngle:0,sweepAngle:Math.PI}],
  holes:[[{type:"arc",center:[0,1],radius:0.5,startAngle:0,sweepAngle:-2*Math.PI}]]};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};

function rig() {
  const store=new DocumentStore<null>("mm");
  const requests:Array<Record<string,unknown>>=[],notes:[string,string][]=[];
  let revision=0,refuse=false;
  const operation=createExactAppSessionV2(store,false,()=>({async send(input){
    const q=JSON.parse(input);requests.push(q);
    const base_revision=revision;
    const envelope={protocolVersion:2,documentId:q.documentId};
    if(q.op==="planar_srf"&&refuse)return {kind:"reply",output:JSON.stringify({...envelope,ok:false,revision,
      error:{code:"profileRejected"}})};
    if(["planar_srf","loft_sections","extrude_profile"].includes(q.op))revision++;
    const views=revision?[{entityId:"planar-sheet",display:{kind:"body",status:"ready",placement,
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face-a"],edgeSegmentIds:["edge-a"]}}]:[];
    const result=q.op==="read"?{op:q.op,undoDepth:revision,redoDepth:0,views}:
      {op:q.op,reply:{base_revision,revision,output:{kind:"edited"}}};
    return {kind:"reply",output:JSON.stringify({...envelope,ok:true,revision,result})};
  },dispose(){}}),()=>"planar-app-doc");
  const run=(name:string,args:string,eligible=()=>true,authorized?:()=>boolean)=>
    executeExactAppCommandV2(operation,eligible,name,args,"mm",undefined,undefined,"Planar fixture",
      (level,text)=>notes.push([level,text]),authorized);
  return {store,operation,requests,notes,run,refuse:()=>{refuse=true;}};
}

describe("PlanarSrf exact App routing",()=>{
  it("claims a fresh exact document for an explicit analytic profile and publishes exactly one edit",async()=>{
    const h=rig();
    const parsed=resolveCommandInput("PlanarSrf "+JSON.stringify(sheet),undefined,{authority:"exactV2"});
    expect(parsed?.spec.name).toBe("PlanarSrf");
    expect(await h.run(parsed!.spec.name,parsed!.rawArgs)).toBe(true);
    expect(h.requests.map(r=>r.op)).toEqual(["open","read","planar_srf","read"]);
    expect(h.requests[2]).toEqual({protocolVersion:2,documentId:"planar-app-doc",expectedRevision:0,op:"planar_srf",profile:sheet});
    expect(h.notes[h.notes.length-1]).toEqual(["result","Exact PlanarSrf: published."]);
    expect(h.store.getKernelReadProjectionV2()).toMatchObject({revision:1,undoDepth:1,redoDepth:0});
    expect(h.store.getSnapshot().sceneMeshes).toEqual([]);
    expect(h.store.getSnapshot().sceneCurves).toEqual([]);
  });

  it("keeps ordinary no-JSON commands unchanged, but refuses picks and defaults once exact-lock is established",async()=>{
    const h=rig();
    expect(await h.run("PlanarSrf","")).toBe(false);
    expect(await h.run("PlanarSrf","Width=2 Height=3")).toBe(false);
    expect(h.requests).toEqual([]);
    expect(await h.run("PlanarSrf",JSON.stringify(sheet))).toBe(true);
    const count=h.requests.length,before=h.store.getKernelReadProjectionV2();
    expect(await h.run("PlanarSrf","")).toBe(true);
    expect(await h.run("PlanarSrf","Width=2 Height=3")).toBe(true);
    expect(h.requests).toHaveLength(count);
    expect(h.store.getKernelReadProjectionV2()).toBe(before);
    expect(h.notes.slice(-2).every(([level,message])=>level==="error"&&message.includes("explicit analytic"))).toBe(true);
  });

  it("consumes malformed and rejected explicit commands without legacy fallthrough or scene edits",async()=>{
    const h=rig();
    expect(await h.run("PlanarSrf",JSON.stringify(sheet)+";Delete")).toBe(true);
    expect(await h.run("PlanarSrf",JSON.stringify({...sheet,displacement:[0,0,0]}))).toBe(true);
    expect(await h.run("PlanarSrf",JSON.stringify(sheet),()=>false)).toBe(true);
    expect(await h.run("PlanarSrf",JSON.stringify(sheet),()=>true,()=>false)).toBe(true);
    expect(h.requests).toEqual([]);
    h.refuse();
    expect(await h.run("PlanarSrf",JSON.stringify(sheet))).toBe(true);
    expect(h.requests.map(r=>r.op)).toEqual(["open","read","planar_srf"]);
    expect(h.store.getKernelReadProjectionV2()).toMatchObject({revision:0,undoDepth:0});
    expect(h.notes[h.notes.length-1]?.[0]).toBe("error");
  });

  it("rejects duplicate raw body IDs before opening a Rust owner",async()=>{
    const h=rig();
    const raw=JSON.stringify(sheet).replace('"bodyId":"planar-sheet"','"bodyId":"first","bodyId":"last"');
    expect(await h.run("PlanarSrf",raw)).toBe(true);
    expect(h.requests).toEqual([]);
    expect(h.notes).toEqual([["error","Exact PlanarSrf: invalid analytic JSON (duplicate-key)."]]);
  });

  it.each([["Loft","loft_sections"],["ExtrudeCrv","extrude_profile"]])("preserves existing %s analytic routing",async(name,op)=>{
    const h=rig();
    expect(await h.run(name,'{"bodyId":"existing"}')).toBe(true);
    expect(h.requests.map(r=>r.op)).toEqual(["open","read",op,"read"]);
    expect(h.notes[h.notes.length-1]).toEqual(["result","Exact "+name+": published."]);
  });

  it("treats a multiline analytic token as a single intent, including semicolons and comment glyphs in its id",async()=>{
    const h=rig(), profile={...sheet,bodyId:"sheet;Delete//still-an-id"};
    const raw="!_PlanarSrf "+JSON.stringify(profile,null,2);
    const segments=parseWorkbenchMacroV2(raw);
    expect(segments).toHaveLength(1);
    const parsed=resolveCommandInput(segments[0],undefined,{authority:"exactV2"});
    expect(await h.run(parsed!.spec.name,parsed!.rawArgs)).toBe(true);
    expect(h.requests.map(q=>q.op)).toEqual(["open","read","planar_srf","read"]);
    expect(h.requests[2].profile).toEqual(profile);
    expect(parseWorkbenchMacroV2("!_Box; _Delete")).toEqual(["Box","Delete"]);
  });
});
