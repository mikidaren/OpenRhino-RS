import {runCanonical,type CanonicalReply,type CanonicalRequest} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";
import {canonicalPart} from "./prismPilot";
import {checkProfileMap} from "./prismProfile";

type Request=Extract<CanonicalRequest,{op:"createWorldProfile"}>;
type Reply=Extract<CanonicalReply,{ok:true}>;
type Point=Request["outer"][number];

export type CanonicalExtrusionInput=Readonly<{
  profileId:string;
  /** Signed world-Z displacement in metres, independent of the viewport CPlane. */
  height:number;
}>;

const profileError="Select one committed closed horizontal straight-edged profile.";
const frameKeys=["origin","x_axis","y_axis","normal"] as const;
const xyz=["x","y","z"] as const;

/** The caller supplies the live scene curves and selection (after checking
 * visibility and locks), not a model-generated or UI-preview ring.
 * Returns the source identity for the caller's current-document check. */
export function canonicalExtrusionPlan(input:CanonicalExtrusionInput,curves:readonly CurveData[],
    selectedCurveIds:readonly string[],shellId:string) {
  const {profileId,height}=input;
  if (!profileId || profileId.trim()!==profileId ||
      selectedCurveIds.length!==1 || selectedCurveIds[0]!==profileId) throw Error(profileError);
  const matches=curves.filter(curve=>curve.id===profileId);
  const source=matches[0];
  if (matches.length!==1 || !source || !source.closed || source.bakeSource ||
      !["Polyline","Polygon","Rectangle"].includes(source.kind) ||
      source.points.length<3 || source.points.length>129) throw Error(profileError);
  if (!/^[A-Za-z0-9_.:-]{1,128}$/.test(shellId) || curves.some(curve=>curve.id===shellId))
    throw Error("Invalid exact extrusion identity.");
  if (!Number.isFinite(height) || !height) throw Error("Exact extrusion requires a finite nonzero world-Z height.");

  const first=source.points[0]!;
  const outer=source.points.map(({x,y,z}):Point=>{
    // Do not fit, flatten or reorient a tilted profile: ordinary ExtrudeCrv
    // moves in world Z, not perpendicular to the selected plane.
    if (![x,y,z].every(Number.isFinite) || z!==first.z) throw Error(profileError);
    return [x,y,z];
  });
  const a=outer[0]!,b=outer[outer.length-1]!;
  if (a.every((x,i)=>x===b[i])) outer.pop();
  if (outer.length<3 || outer.length>128) throw Error(profileError);
  outer.push([...a]);
  const sign=height<0?-1:1;
  const placement={
    origin:{x:first.x,y:first.y,z:first.z},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:sign,z:0},normal:{x:0,y:0,z:sign},
  };
  // A prepared request can be used later without borrowing mutable source points.
  outer.forEach(Object.freeze);
  Object.freeze(outer);
  Object.values(placement).forEach(Object.freeze);
  Object.freeze(placement);
  const request:Request={protocolVersion:1,unit:"m",op:"createWorldProfile",shellId,outer,height:Math.abs(height),placement};
  return Object.freeze({source,request:Object.freeze(request)});
}

function checkReceipt(request:Request,reply:Reply) {
  const {body,localTopology,localMesh,triangleFaceIds}=reply;
  const {shellId,outer,height,placement}=request;
  const count=outer.length-1;
  const baseId=shellId+"/face/z-",topId=shellId+"/face/z+";
  const faceIds=new Set(body.shell.faces);
  const topoIds=new Set(localTopology.faces.map(f=>f.faceId));
  const expectedXY=new Set(outer.slice(0,-1).map(([x,y])=>
    [x-placement.origin.x,placement.normal.z*(y-placement.origin.y)].join(",")));
  const covers=(points:Point[],z:number)=>{
    const ids=new Set(points.map(([x,y])=>[x,y].join(",")));
    return points.length===count && ids.size===count && points.every(([x,y,h])=>h===z && expectedXY.has([x,y].join(",")));
  };
  const cap=(id:string,z:number)=>{
    const corners=localTopology.faces.find(f=>f.faceId===id)?.loops[0]?.corners;
    return !!corners && covers(corners,z);
  };
  const vertices=body.vertices.map(v=>v.point);
  if (body.shell.id!==shellId || localTopology.shellId!==shellId || localMesh.id!==shellId ||
      body.shell.topFace!==topId || localTopology.topFaceId!==topId ||
      !frameKeys.every(key=>xyz.every(axis=>body.placement[key][axis]===placement[key][axis])) ||
      faceIds.size!==count+2 || body.shell.faces.length!==faceIds.size ||
      topoIds.size!==faceIds.size || localTopology.faces.length!==topoIds.size ||
      ![...faceIds].every(id=>topoIds.has(id)) ||
      body.faces.length!==faceIds.size || new Set(body.faces.map(f=>f.id)).size!==faceIds.size ||
      !body.faces.every(f=>faceIds.has(f.id) && f.loops.length===1) ||
      !localTopology.faces.every(f=>f.loops.length===1 && !f.loops[0]!.inner) ||
      expectedXY.size!==count || vertices.length!==count*2 ||
      !covers(vertices.filter(p=>p[2]===0),0) || !covers(vertices.filter(p=>p[2]===height),height) ||
      !cap(baseId,0) || !cap(topId,height) || localMesh.indices.length!==triangleFaceIds.length*3)
    throw Error("Inconsistent exact extrusion receipt.");
  checkProfileMap(shellId,localTopology.faces,triangleFaceIds);
}

/** Rust is the only constructor. This validates intent correlation, then
 * builds the display projection; it deliberately cannot write or consume a curve. */
export async function solveCanonicalExtrusion(plan:ReturnType<typeof canonicalExtrusionPlan>,layer:string,
    solve:(request:Request)=>Promise<CanonicalReply>=runCanonical) {
  const reply=await solve(plan.request);
  if (!reply.ok) throw Error("Rust B-Rep: "+reply.error);
  try { checkReceipt(plan.request,reply); }
  catch { throw Error("Inconsistent exact extrusion receipt."); }
  return canonicalPart(reply,layer);
}
