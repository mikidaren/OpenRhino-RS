import {expect,it} from "vitest";
import {exactSelectionTransformGhostV2} from "./exactTransformGhostV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2,KernelPointCacheV2} from "./kernelReadProjectionV2";
const xyz=(x:number,y:number,z:number)=>({x,y,z});
const pose={origin:xyz(0,0,0),x_axis:xyz(1,0,0),y_axis:xyz(0,1,0),normal:xyz(0,0,1)};
const body:KernelRenderCacheV2={bodyId:"body",placement:pose,positions:[[0,0,0],[2,0,0],[0,2,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[[0,0,0],[2,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]};
const point=(id:string,x:number):KernelPointCacheV2=>({entityId:id,point:xyz(x,4,0)});
const owner={kind:"definition" as const,id:"def"};
const layer=(id:string,visible:boolean)=>({id,name:id,visible,locked:false,expanded:true,parent:null,material:null,color:[0,0,0,255] as const,plot_color:[0,0,0,255] as const,plot_weight_mm:0});
const matrix=[[1,0,0,10],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
function view(members:readonly {id:string;cache:KernelRenderCacheV2|KernelPointCacheV2;layer:string}[]):KernelReadProjectionV2{
  return {documentId:"doc",revision:1,undoDepth:1,redoDepth:0,caches:[body],unavailable:[],documentGraph:{
    status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],groups:[],
    layers:[layer("visible",true),layer("hidden",false)],
    definitions:[{id:"def",name:"def",members:members.map(m=>m.id),description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:""}],
    objects:members.map(m=>({id:m.id,name:m.id,entityId:"bodyId" in m.cache?m.cache.bodyId:m.cache.entityId,owner,
      mode:"definition_member" as const,layer:m.layer,material:null,material_source:"layer" as const})),
    instances:[{id:"instance",name:"instance",owner:{kind:"model" as const},mode:"normal",definition:"def",layer:"visible",material:null,
      material_source:"layer",native_transform:matrix,metre_transform:matrix}],
    definitionViews:members.map(m=>({objectId:m.id,cache:m.cache}))}};
}
it("keeps native loose and visible instance point markers strictly after all native surface vertices",()=>{
  const v=view([{id:"member-body",cache:{...body,bodyId:"member"},layer:"visible"},
    {id:"member-point",cache:point("member-point",3),layer:"visible"},{id:"hidden-point",cache:point("hidden",6),layer:"hidden"}]);
  const ghost=exactSelectionTransformGhostV2({bodies:[body],curves:[],points:[point("loose",1)],instances:["instance"]},v);
  expect(ghost.previewPointCount).toBe(2);
  expect(ghost.positions.slice(-2)).toEqual([[1,4,0],[13,4,0]]);
  expect(ghost.positions.slice(0,-2)).toEqual([[0,0,0],[2,0,0],[0,2,0],[10,0,0],[12,0,0],[10,2,0]]);
  expect(ghost.indices).toEqual([0,1,2,3,4,5]);
  expect(ghost.indices.every(i=>i<ghost.positions.length-ghost.previewPointCount!)).toBe(true);
});
it("does not silently truncate visible occurrence members at the old 4096 traversal cap",()=>{
  const members=Array.from({length:4100},(_,i)=>({id:"point-"+i,cache:point("p-"+i,i),layer:"visible"}));
  const ghost=exactSelectionTransformGhostV2({bodies:[],curves:[],instances:["instance"]},view(members));
  expect(ghost.previewPointCount).toBe(4100);
  expect(ghost.positions).toHaveLength(4100);
  expect(ghost.positions[4099]).toEqual([4109,4,0]);
  expect(ghost.edges).toEqual([]);
});
