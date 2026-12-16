import {expect,it,vi} from "vitest";
import type {CanonicalReply} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";
import {makeBox} from "../../core/geometry/meshBuilders";
import {canonicalExtrusionPlan,solveCanonicalExtrusion} from "./canonicalExtrusion";

vi.mock("../../api/canonicalKernel",()=>({runCanonical:vi.fn()}));

const xy=[[10,20],[16,20],[16,23],[13,23],[13,26],[10,26]] as const;
const profile=():CurveData=>({id:"authored-l",closed:true,kind:"Polyline",layer:"Profiles",
  points:xy.map(([x,y])=>({x,y,z:13.2}))});
const peer:CurveData={id:"neighbor",kind:"Line",closed:false,points:[{x:1,y:2,z:0},{x:4,y:2,z:0}]};
const input={profileId:"authored-l",height:-.15};

function stub(plan:ReturnType<typeof canonicalExtrusionPlan>, height=plan.request.height):Extract<CanonicalReply,{ok:true}> {
  const {shellId,outer,placement}=plan.request;
  const origin=placement.origin,sign=placement.normal.z;
  const points=outer.slice(0,-1).map(([x,y]):[number,number]=>[x-origin.x,sign*(y-origin.y)]);
  const ring=(z:number)=>points.map(([x,y]):[number,number,number]=>[x,y,z]);
  const base=ring(0),end=ring(height);
  const faceData=[{role:"z-",corners:base},{role:"z+",corners:end},
    ...points.map((_,i)=>({role:"wall/"+i,corners:[base[i]!,base[(i+1)%points.length]!,
      end[(i+1)%points.length]!,end[i]!]}))];
  const faces=faceData.map(({role,corners})=>({faceId:shellId+"/face/"+role,
    loops:[{loopId:shellId+"/loop/"+role,inner:false,corners,edgeIds:corners.map((_,i)=>role+i)}]}));
  const topFace=shellId+"/face/z+";
  const triangleFaceIds=faces.flatMap((f,i)=>Array(i<2?points.length-2:2).fill(f.faceId));
  const localMesh={...makeBox(1,1,1,{x:0,y:0,z:.5}),id:shellId,indices:triangleFaceIds.flatMap(()=>[0,1,2])};
  return {ok:true,protocolVersion:1,unit:"m",body:{
    format:"tomo.brep/1",placement:structuredClone(placement),shell:{id:shellId,topFace,faces:faces.map(f=>f.faceId)},
    vertices:[...base,...end].map((point,i)=>({id:"vertex"+i,point})),edges:[],coedges:[],loops:[],
    faces:faces.map(f=>({id:f.faceId,loops:f.loops.map(l=>l.loopId)})),
  },localTopology:{shellId,topFaceId:topFace,volume:27*height,faces},localMesh,triangleFaceIds};
}

it.each([.15,-.15])("plans a signed world-Z profile at its authored elevation (%s m)",async height=>{
  const source=profile(),before=structuredClone(source);
  source.points.push({...source.points[0]!});
  before.points.push({...before.points[0]!});
  const plan=canonicalExtrusionPlan({...input,height},[peer,source],[source.id!],"new-shell");
  expect(plan.source).toBe(source);
  expect(plan.request).toMatchObject({op:"createWorldProfile",protocolVersion:1,unit:"m",shellId:"new-shell",height:.15,
    placement:{origin:{x:10,y:20,z:13.2},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:Math.sign(height),z:0},
      normal:{x:0,y:0,z:Math.sign(height)}},
    outer:[...xy,xy[0]].map(([x,y])=>[x,y,13.2])});
  const solve=vi.fn(async()=>stub(plan));
  const result=await solveCanonicalExtrusion(plan,"Solids",solve);
  expect(solve).toHaveBeenCalledOnce();
  expect(result.owner.shellId).toBe("new-shell");
  expect(result.owner.archive.body.placement.normal.z).toBe(Math.sign(height));
  expect(result.mesh.layer).toBe("Solids");
  expect(source).toEqual(before);
  expect(peer.points).toEqual([{x:1,y:2,z:0},{x:4,y:2,z:0}]);
});

it("requires one unambiguous committed, explicitly closed horizontal straight-edged source",()=>{
  const source=profile();
  const plan=(curves:CurveData[],selected:string[]=["authored-l"],shell="solid")=>
    canonicalExtrusionPlan(input,curves,selected,shell);
  expect(()=>plan([source,{...source}])).toThrow(/profile/i);
  expect(()=>plan([source,peer],["authored-l","neighbor"])).toThrow(/profile/i);
  expect(()=>plan([source],[])).toThrow(/profile/i);
  expect(()=>plan([{...source,id:undefined}])).toThrow(/profile/i);
  expect(()=>plan([source],["old-id"])).toThrow(/profile/i);
  expect(()=>plan([source],["authored-l"],"authored-l")).toThrow(/identity/i);
  expect(()=>plan([source],["authored-l"],"not/a/shell")).toThrow(/identity/i);
  for(const unsupported of [
    {...source,closed:false}, {...source,kind:"Circle" as const},
    {...source,points:source.points.map((p,i)=>({...p,z:i===2?13.3:p.z}))},
    {...source,bakeSource:{}} as CurveData,
  ]) expect(()=>plan([unsupported])).toThrow(/profile/i);
  for(const height of [0,NaN,Infinity]) expect(()=>canonicalExtrusionPlan({...input,height},[source],["authored-l"],"solid"))
    .toThrow(/height/i);
  expect(()=>plan([{...source,kind:"Polygon"}])).not.toThrow();
});

it.each(["missingCap","wrongNormal","wrongHeight","wrongPlan","wrongIdentity"] as const)(
  "refuses a successful but inconsistent extrusion receipt: %s",async invalid=>{
    const source=profile(),original=structuredClone(source);
    const plan=canonicalExtrusionPlan(input,[source],["authored-l"],"solid");
    const reply=stub(plan,invalid==="wrongHeight"?.2:undefined);
    if (invalid==="missingCap") reply.localTopology.faces=reply.localTopology.faces.filter(f=>!f.faceId.endsWith("/z-"));
    if (invalid==="wrongNormal") reply.body.placement.normal.z=1;
    if (invalid==="wrongPlan") reply.localTopology.faces[0]!.loops[0]!.corners[0]![0]+=.1;
    if (invalid==="wrongIdentity") reply.body.shell.id="other";
    await expect(solveCanonicalExtrusion(plan,"Default",async()=>reply)).rejects.toThrow(/receipt/i);
    expect(source).toEqual(original);
  },
);

it("does not turn a rejected kernel profile into a display-only result",async()=>{
  const plan=canonicalExtrusionPlan(input,[profile()],["authored-l"],"solid");
  await expect(solveCanonicalExtrusion(plan,"Default",async()=>({ok:false,protocolVersion:1,unit:"m",error:"invalidProfile"})))
    .rejects.toThrow(/invalidProfile/);
});
