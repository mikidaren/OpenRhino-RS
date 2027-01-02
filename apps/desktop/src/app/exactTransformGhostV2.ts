import type {ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {KernelDisplayPlacementV2,KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {TriMeshData} from "../types/blueprint";

type P=[number,number,number];
type M4=readonly (readonly number[])[];
function worldPoint({origin,x_axis:x,y_axis:y,normal:z}:KernelDisplayPlacementV2,p:readonly number[],point:boolean):P {
  return (["x","y","z"] as const).map(k=>(point?origin[k]:0)+x[k]*p[0]+y[k]*p[1]+z[k]*p[2]) as P;
}
function applyM4(m:M4,p:P,point:boolean):P {
  return [
    m[0]![0]!*p[0]+m[0]![1]!*p[1]+m[0]![2]!*p[2]+(point?m[0]![3]!:0),
    m[1]![0]!*p[0]+m[1]![1]!*p[1]+m[1]![2]!*p[2]+(point?m[1]![3]!:0),
    m[2]![0]!*p[0]+m[2]![1]!*p[1]+m[2]![2]!*p[2]+(point?m[2]![3]!:0),
  ];
}
function mulM4(a:M4,b:M4):number[][] {
  return [0,1,2].map(r=>[0,1,2,3].map(c=>
    a[r]![0]!*b[0]![c]!+a[r]![1]!*b[1]![c]!+a[r]![2]!*b[2]![c]!+(c===3?a[r]![3]!:0)
  ));
}
const IDENTITY_M4:M4=[[1,0,0,0],[0,1,0,0],[0,0,1,0]];

function appendInstancesGhost(ghost:TriMeshData,markers:P[],instanceIds:readonly string[],view:KernelReadProjectionV2|undefined){
  const g=view?.documentGraph;
  if(g?.status!=="ready"||!instanceIds.length)return;
  const defs=new Map(g.definitions.map(d=>[d.id,d]));
  const insts=new Map(g.instances.map(i=>[i.id,i]));
  const views=new Map(g.definitionViews.map(v=>[v.objectId,v.cache]));
  const objects=new Map(g.objects.map(o=>[o.id,o]));
  const layers=new Map(g.layers.map(l=>[l.id,l]));
  const visible=(row:{mode:string;layer:string})=>{
    if(row.mode==="hidden")return false;
    const seen=new Set<string>();
    for(let id:string|null=row.layer;id!==null;){
      if(seen.has(id))return false;seen.add(id);
      const layer=layers.get(id);if(!layer?.visible)return false;
      id=layer.parent;
    }
    return true;
  };
  // An editable native occurrence is already fully expanded by the viewport.
  // Match its visible hierarchy; do not silently truncate its legitimate
  // definition leaves at an unrelated 4096 traversal/display threshold.
  const path=new Set<string>();
  type Frame={id:string;world:M4;members:readonly string[];next:number};
  for(const root of instanceIds){
    const frames:Frame[]=[];
    const enter=(id:string,parent:M4)=>{
      if(path.has(id))return;
      const item=insts.get(id);if(!item||!visible(item))return;
      const def=defs.get(item.definition);if(!def)return;
      path.add(id);frames.push({id,world:mulM4(parent,item.metre_transform),members:def.members,next:0});
    };
    enter(root,IDENTITY_M4);
    // Explicit DFS stack: the actual finite validated definition hierarchy
    // bounds the traversal, and an ancestor ID guard avoids cycles without
    // arbitrary depth/member truncation or unbounded JS recursion.
    while(frames.length){
      const frame=frames[frames.length-1];
      if(frame.next===frame.members.length){path.delete(frame.id);frames.pop();continue;}
      const memberId=frame.members[frame.next++],world=frame.world;
      if(insts.has(memberId)){enter(memberId,world);continue;}
      const member=objects.get(memberId);
      const cache=views.get(memberId);if(!cache||!member||!visible(member))continue;
      if("point" in cache){
        markers.push(applyM4(world,[cache.point.x,cache.point.y,cache.point.z],true));
      }else if("entityId" in cache){
        let prev:P|undefined;
        for(const s of cache.positions){
          const pt=applyM4(world,worldPoint(cache.placement,s,true),true);
          if(prev)ghost.edges.push(prev,pt);
          prev=pt;
        }
      }else{
        const offset=ghost.positions.length;
        for(const i of cache.indices)ghost.indices.push(i+offset);
        for(const p of cache.positions)ghost.positions.push(applyM4(world,worldPoint(cache.placement,p,true),true));
        for(const n of cache.normals)ghost.normals.push(applyM4(world,worldPoint(cache.placement,n,false),false));
        for(const e of cache.edges)ghost.edges.push(applyM4(world,worldPoint(cache.placement,e,true),true));
      }
    }
  }
}

/** A detached viewport-only snapshot; triangles come only from body display
 * caches, and curve samples remain line segments. It is never authored. */
export function exactSelectionTransformGhostV2(
  {bodies,curves,points,instances}:Pick<ExactBatchSelectionV2,"bodies"|"curves"|"points"|"instances">,
  view?:KernelReadProjectionV2,
):TriMeshData {
  const ghost:TriMeshData={id:"interactive-exact-source",name:"Exact preview",layer:"Preview",color:[94,234,212],
    positions:[],normals:[],indices:[],edges:[]};
  for(const cache of bodies){
    const offset=ghost.positions.length;
    for(const i of cache.indices)ghost.indices.push(i+offset);
    for(const p of cache.positions)ghost.positions.push(worldPoint(cache.placement,p,true));
    for(const p of cache.normals)ghost.normals.push(worldPoint(cache.placement,p,false));
    for(const p of cache.edges)ghost.edges.push(worldPoint(cache.placement,p,true));
  }
  // Point markers join the native ghost only after every body/instance
  // surface. The renderer's trailing-marker contract must never remove
  // instance vertices or classify a loose point as an indexed triangle.
  const markers:P[]=(points??[]).map(({point:{x,y,z}})=>[x,y,z]);
  for(const cache of curves){
    let previous: P | undefined;
    for(const sample of cache.positions){
      const point=worldPoint(cache.placement,sample,true);
      if(previous)ghost.edges.push(previous,point);
      previous=point;
    }
  }
  if(instances?.length)appendInstancesGhost(ghost,markers,instances,view);
  if(markers.length)ghost.previewPointCount=markers.length;
  for(const p of markers){ghost.positions.push(p);ghost.normals.push([0,0,0]);}
  return ghost;
}

export function exactTransformGhostV2(cache:KernelRenderCacheV2):TriMeshData {
  return exactSelectionTransformGhostV2({bodies:[cache],curves:[]});
}

export function exactSubobjectTransformGhostV2(
  cache:KernelRenderCacheV2|undefined,
  pick:{kind:string;id:string},
  center:P,
):TriMeshData {
  const ghost:TriMeshData={id:pick.id,name:pick.id,layer:"Default",color:[255,217,77],
    positions:[],normals:[],indices:[],edges:[]};
  if(cache&&pick.kind==="face"){
    const remap=new Map<number,number>();
    for(let i=0;i<cache.triangleFaceIds.length;i++){
      if(cache.triangleFaceIds[i]!==pick.id)continue;
      const tri=cache.indices.slice(i*3,i*3+3);
      for(const idx of tri){
        let out=remap.get(idx);
        if(out===undefined){
          out=ghost.positions.length;
          remap.set(idx,out);
          ghost.positions.push(worldPoint(cache.placement,cache.positions[idx]!,true));
          ghost.normals.push(worldPoint(cache.placement,cache.normals[idx]!,false));
        }
        ghost.indices.push(out);
      }
      const [a,b,c]=tri.map(idx=>worldPoint(cache.placement,cache.positions[idx]!,true));
      ghost.edges.push(a!,b!,b!,c!,c!,a!);
    }
  }else if(cache&&pick.kind==="edge"){
    for(let i=0;i<cache.edgeSegmentIds.length;i++){
      if(cache.edgeSegmentIds[i]!==pick.id)continue;
      ghost.edges.push(
        worldPoint(cache.placement,cache.edges[2*i]!,true),
        worldPoint(cache.placement,cache.edges[2*i+1]!,true),
      );
    }
  }
  if(!ghost.positions.length&&!ghost.edges.length){
    ghost.positions.push(center);
    ghost.normals.push([0,0,1]);
    ghost.previewPointCount=1;
  }
  return ghost;
}

export function transformGhostCenter(ghost:TriMeshData|undefined):P|undefined {
  if(!ghost)return;
  const center=[0,1,2].map(i=>{
    let min=Infinity,max=-Infinity;
    for(const points of [ghost.positions,ghost.edges])for(const p of points){
      min=Math.min(min,p[i]!);max=Math.max(max,p[i]!);
    }
    return min/2+max/2;
  }) as P;
  return center.every(Number.isFinite)?center:undefined;
}

/** Detached display-only references for a multi-component gesture. Native
 * deformation/validation is still a single transform_subobjects command. */
export function exactSubobjectsTransformGhostV2(view:KernelReadProjectionV2,
  picks:readonly {kind:string;id:string;bodyId:string}[],center:P):TriMeshData {
  const ghost:TriMeshData={id:"interactive-exact-components",name:"Exact component preview",layer:"Preview",color:[255,217,77],positions:[],normals:[],indices:[],edges:[]};
  const byId=new Map(view.caches.map(c=>[c.bodyId,c]));
  const markers:P[]=[];
  for(const pick of picks){
    const cache=byId.get(pick.bodyId);
    let at=center;
    if(cache&&pick.kind==="vertex"){
      const v=cache.topologyVertices?.find(v=>v.id===pick.id);
      if(v)at=worldPoint(cache.placement,v.position,true);
    }
    const child=exactSubobjectTransformGhostV2(cache,pick,at);
    const offset=ghost.positions.length;
    const points=child.previewPointCount??0;
    for(let i=0;i<child.positions.length-points;i++){
      ghost.positions.push(child.positions[i]!);ghost.normals.push(child.normals[i]!);
    }
    for(const i of child.indices)ghost.indices.push(i+offset);
    for(const edge of child.edges)ghost.edges.push(edge);
    for(const pt of child.positions.slice(child.positions.length-points))markers.push(pt);
  }
  for(const pt of markers){ghost.positions.push(pt);ghost.normals.push([0,0,0]);}
  if(markers.length)ghost.previewPointCount=markers.length;
  return ghost;
}
