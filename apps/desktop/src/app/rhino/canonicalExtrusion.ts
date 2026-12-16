import {runCanonical,type CanonicalReply,type CanonicalRequest} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";
import {canonicalPart} from "./prismPilot";
import {checkPiercedExtrusionCaps} from "./canonicalPiercedExtrusion";
import {checkProfileMap} from "./prismProfile";

type Request=Extract<CanonicalRequest,{op:"createWorldProfile"}>;
type Reply=Extract<CanonicalReply,{ok:true}>;
type Point=Request["outer"][number];

export type CanonicalExtrusionInput=Readonly<{
  profileId:string;
  /** Optional second selected contour. Neither ID declares outer/inner. */
  secondProfileId?:string;
  /** Signed world-Z displacement in metres, independent of the viewport CPlane. */
  height:number;
}>;

const profileError="Select one committed closed horizontal straight-edged profile.";
const pairError="Select two committed closed horizontal straight-edged profiles at one elevation, one strictly inside the other.";
const frameKeys=["origin","x_axis","y_axis","normal"] as const;
const xyz=["x","y","z"] as const;

export function sameExtrusionSelection(ids:readonly string[],selected:readonly string[]) {
  return selected.length===ids.length && new Set(selected).size===ids.length &&
    ids.every(id=>selected.includes(id));
}

function sourceRing(id:string,curves:readonly CurveData[],error:string) {
  const matches=curves.filter(curve=>curve.id===id),source=matches[0];
  if (matches.length!==1 || !source || !source.closed || source.bakeSource ||
      !["Polyline","Polygon","Rectangle"].includes(source.kind) ||
      source.points.length<3 || source.points.length>129) throw Error(error);

  const first=source.points[0]!;
  const ring=source.points.map(({x,y,z}):Point=>{
    // Ordinary extrusion is along world Z. Never fit or flatten a source.
    if (![x,y,z].every(Number.isFinite) || z!==first.z) throw Error(error);
    return [x,y,z];
  });
  const a=ring[0]!,b=ring[ring.length-1]!;
  if (a.every((x,i)=>x===b[i])) ring.pop();
  if (ring.length<3 || ring.length>128) throw Error(error);
  ring.push([...a]);
  ring.forEach(Object.freeze);
  Object.freeze(ring);
  return {source,ring};
}

function strictlyEnclosingBounds(a:Point[],b:Point[]) {
  return ([0,1] as const).every(k=>{
    const outer=a.map(p=>p[k]),inner=b.map(p=>p[k]);
    return Math.min(...outer)<Math.min(...inner) && Math.max(...outer)>Math.max(...inner);
  });
}

/** The caller supplies the committed scene and its live selection. The only
 * candidate ordering comes from strict bounds; Rust proves actual containment. */
export function canonicalExtrusionPlan(input:CanonicalExtrusionInput,curves:readonly CurveData[],
    selectedCurveIds:readonly string[],shellId:string) {
  const {profileId,secondProfileId,height}=input;
  const ids=secondProfileId===undefined?[profileId]:[profileId,secondProfileId];
  const error=ids.length===1?profileError:pairError;
  if (ids.some(id=>typeof id!=="string" || !id || id.trim()!==id) ||
      new Set(ids).size!==ids.length || !sameExtrusionSelection(ids,selectedCurveIds)) throw Error(error);
  if (!/^[A-Za-z0-9_.:-]{1,128}$/.test(shellId) || curves.some(curve=>curve.id===shellId))
    throw Error("Invalid exact extrusion identity.");
  if (!Number.isFinite(height) || !height) throw Error("Exact extrusion requires a finite nonzero world-Z height.");

  let outside=sourceRing(profileId,curves,error);
  let hole=secondProfileId===undefined?undefined:sourceRing(secondProfileId,curves,error);
  if (hole) {
    if (outside.ring[0]![2]!==hole.ring[0]![2]) throw Error(error);
    if (!strictlyEnclosingBounds(outside.ring,hole.ring)) {
      if (!strictlyEnclosingBounds(hole.ring,outside.ring)) throw Error(error);
      [outside,hole]=[hole,outside];
    }
  }
  const {source,ring:outer}=outside;
  const [x,y,z]=outer[0]!,sign=height<0?-1:1;
  const placement={origin:{x,y,z},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:sign,z:0},normal:{x:0,y:0,z:sign}};
  Object.values(placement).forEach(Object.freeze);
  Object.freeze(placement);
  const request:Request={protocolVersion:1,unit:"m",op:"createWorldProfile",shellId,outer,height:Math.abs(height),placement};
  if (hole) {
    request.innerRings=[hole.ring];
    Object.freeze(request.innerRings);
  }
  return Object.freeze({source,sources:Object.freeze(hole?[source,hole.source]:[source]),request:Object.freeze(request)});
}

function checkReceipt(request:Request,reply:Reply) {
  const {body,localTopology,localMesh,triangleFaceIds}=reply;
  const {shellId,outer,height,placement}=request;
  const baseId=shellId+"/face/z-",topId=shellId+"/face/z+";
  const faceIds=new Set(body.shell.faces);
  const topoIds=new Set(localTopology.faces.map(f=>f.faceId));
  const invalid=()=>{throw Error("Inconsistent exact extrusion receipt.");};
  if (body.format!=="tomo.brep/1" || body.shell.id!==shellId || localTopology.shellId!==shellId ||
      localMesh.id!==shellId || body.shell.topFace!==topId || localTopology.topFaceId!==topId ||
      !Number.isFinite(localTopology.volume) || localTopology.volume<=0 ||
      !frameKeys.every(key=>xyz.every(axis=>body.placement[key][axis]===placement[key][axis])) ||
      body.shell.faces.length!==faceIds.size || topoIds.size!==faceIds.size ||
      localTopology.faces.length!==topoIds.size || ![...faceIds].every(id=>topoIds.has(id)) ||
      body.faces.length!==faceIds.size || new Set(body.faces.map(f=>f.id)).size!==faceIds.size ||
      !body.faces.every(f=>faceIds.has(f.id)) || localMesh.indices.length!==triangleFaceIds.length*3) invalid();
  if (request.innerRings?.length) {
    checkPiercedExtrusionCaps(request,reply);
    return;
  }
  const count=outer.length-1;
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
  if (faceIds.size!==count+2 || !body.faces.every(f=>f.loops.length===1) ||
      !localTopology.faces.every(f=>f.loops.length===1 && !f.loops[0]!.inner) ||
      expectedXY.size!==count || vertices.length!==count*2 ||
      !covers(vertices.filter(p=>p[2]===0),0) || !covers(vertices.filter(p=>p[2]===height),height) ||
      !cap(baseId,0) || !cap(topId,height)) invalid();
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
