import type {CanonicalReply,CanonicalRequest} from "../../api/canonicalKernel";
import {checkHoleMap} from "./prismHole";

type Request=Extract<CanonicalRequest,{op:"createWorldProfile"}>;
type Reply=Extract<CanonicalReply,{ok:true}>;
type Point=Request["outer"][number];

function samePoint(a:Point,b:Point|undefined) {
  return a.length===3 && b?.length===3 && a.every((v,i)=>v===b[i]);
}

function sameCycle(actual:Point[],expected:Point[]) {
  const start=expected.findIndex(p=>samePoint(p,actual[0]));
  const n=actual.length;
  return start>=0 && ([1,-1] as const).some(d=>actual.every((p,i)=>samePoint(p,expected[(start+d*i+n)%n])));
}

/** Correlate both canonical caps with the two nominated source rings.
 * Rust certifies topology and tessellates it. Here equal volume or equal
 * vertex counts cannot authorize a different opening. */
export function checkPiercedExtrusionCaps(request:Request,{body,localTopology,triangleFaceIds}:Reply) {
  const hole=request.innerRings?.[0];
  if (!hole || request.innerRings?.length!==1) throw Error("Expected one exact opening.");
  const {shellId,outer,placement,height}=request;
  const vertices=new Map(body.vertices.map(v=>[v.id,v.point]));
  const edges=new Map(body.edges.map(e=>[e.id,e]));
  const coedges=new Map(body.coedges.map(c=>[c.id,c]));
  const loops=new Map(body.loops.map(l=>[l.id,l]));
  if (vertices.size!==body.vertices.length || edges.size!==body.edges.length ||
      coedges.size!==body.coedges.length || loops.size!==body.loops.length) throw Error("Ambiguous exact cap graph.");

  const check=(faceId:string,z:number,ring:Point[],inner:boolean)=>{
    const face=body.faces.find(f=>f.id===faceId);
    const view=localTopology.faces.find(f=>f.faceId===faceId);
    if (face?.loops.length!==2 || view?.loops.length!==2) return false;
    const loop=face.loops.map(id=>loops.get(id)).find(l=>l?.inner===inner);
    const rim=view.loops.find(l=>l.loopId===loop?.id && l.inner===inner);
    const n=ring.length-1;
    if (!loop || rim?.corners.length!==n || rim.edgeIds.length!==n) return false;
    const points:Point[]=[];
    const seen=new Set<string>();
    let useId=loop.first,first:string|undefined,previous:string|undefined;
    for (let i=0;i<n;i++) {
      const use=coedges.get(useId),edge=use && edges.get(use.edge);
      if (!use || !edge || seen.has(useId) || edge.id!==rim.edgeIds[i]) return false;
      seen.add(useId);
      const [start,end]=use.reversed?[edge.end,edge.start]:[edge.start,edge.end];
      if (previous!==undefined && previous!==start) return false;
      first??=start;
      previous=end;
      const point=vertices.get(start);
      if (!point || !samePoint(point,rim.corners[i])) return false;
      points.push(point);
      useId=use.next;
    }
    const expected=ring.slice(0,-1).map(([x,y]):Point=>
      [x-placement.origin.x,placement.normal.z*(y-placement.origin.y),z]);
    return useId===loop.first && first===previous && sameCycle(points,expected);
  };
  const caps=[[shellId+"/face/z-",0],[shellId+"/face/z+",height]] as const;
  if (!caps.every(([id,z])=>check(id,z,outer,false) && check(id,z,hole,true)))
    throw Error("Exact cap does not match its source rings.");

  checkHoleMap(localTopology,triangleFaceIds);
}
