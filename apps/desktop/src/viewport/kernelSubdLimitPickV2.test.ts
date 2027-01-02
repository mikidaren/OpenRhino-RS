import * as T from "three";
import {describe,expect,it} from "vitest";
import {projectKernelBodyDisplayV2,type KernelRenderCacheV2,type KernelDisplayPickV2} from "../app/kernelReadProjectionV2";
import {frontNativeVertex,localSelectionOverlay} from "./kernelLocalSelectionV2";

const base={
  kind:"body",status:"ready",bodyClass:"subd",subdFlat:false,subdCage:{vertexCount:4,faceCount:1,edgeCount:4},
  placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[1,1,0],[0,1,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2,0,2,3],
  triangleFaceIds:["f","f"],edges:[[0,0,0],[1,0,0],[1,0,0],[1,1,0],[1,1,0],[0,1,0],[0,1,0],[0,0,0]],
  edgeSegmentIds:["e0","e1","e2","e3"],
  topologyVertices:[{id:"v0",position:[0,0,0.3]},{id:"v1",position:[1,0,0.3]},{id:"v2",position:[1,1,0.3]},{id:"v3",position:[0,1,0.3]}],
  subdLimitVertices:[{id:"v0",position:[0,0,0]},{id:"v1",position:[1,0,0]},{id:"v2",position:[1,1,0]},{id:"v3",position:[0,1,0]}]
};
function rayPick(cache:KernelRenderCacheV2){
  const camera=new T.OrthographicCamera(-2,2,2,-2,0.01,100);
  camera.position.set(0,0,5);camera.lookAt(0,0,0);camera.updateMatrixWorld();camera.updateProjectionMatrix();
  const plane=new T.Mesh(new T.PlaneGeometry(3,3),new T.MeshBasicMaterial());
  plane.updateMatrixWorld();
  const ray=new T.Raycaster();ray.setFromCamera(new T.Vector2(0,0),camera);
  const hit=ray.intersectObject(plane)[0]!;
  const picked=frontNativeVertex(cache,plane,hit.point,ray,camera,0.03,()=>[plane]);
  plane.geometry.dispose();plane.material.dispose();return picked;
}
describe("native SubD visible vertex correspondence",()=>{
  it("selects a visible smooth limit vertex by its stable native cage ID, without moving authored snap coordinates",()=>{
    const cache=projectKernelBodyDisplayV2("cage",base)!;
    expect(cache.subdLimitVertices).toEqual(base.subdLimitVertices);
    expect(cache.topologyVertices).toEqual(base.topologyVertices);
    expect(cache.topologyVertices?.[0].position).toEqual([0,0,.3]);
    const picked=rayPick(cache)!;expect(picked.index).toBe(0);expect(cache.topologyVertices?.[picked.index].id).toBe("v0");
    expect(picked.point.toArray()).toEqual([0,0,0]);
    expect(rayPick(projectKernelBodyDisplayV2("cage",{...base,subdLimitVertices:undefined})!)).toBeUndefined();
    const pick={bodyId:"cage",kind:"vertex",id:"v0",documentId:"doc",revision:1} as KernelDisplayPickV2;
    const mat=new T.MeshBasicMaterial(),line=new T.LineBasicMaterial(),points=new T.PointsMaterial();
    const overlay=localSelectionOverlay(cache,pick,mat,line,points)!;
    const marker=overlay.children[0] as T.Points;
    expect(marker.name).toBe("exact-selected-vertex");expect(Array.from(marker.geometry.getAttribute("position").array)).toEqual([0,0,0]);
    marker.geometry.dispose();mat.dispose();line.dispose();points.dispose();
  });
  it("flat display retains the same real vertex identity at the authored cage location",()=>{
    const flat={...base,subdFlat:true,topologyVertices:base.subdLimitVertices,subdLimitVertices:base.subdLimitVertices};
    const cache=projectKernelBodyDisplayV2("cage",flat)!;expect(rayPick(cache)?.index).toBe(0);
    expect(cache.subdLimitVertices).toEqual(cache.topologyVertices);
  });
  it("does not invent or reorder a malformed display correspondence",()=>{
    const invalid=[base.subdLimitVertices.slice(1),[base.subdLimitVertices[1],base.subdLimitVertices[0],...base.subdLimitVertices.slice(2)],
      [{...base.subdLimitVertices[0],id:"foreign"},...base.subdLimitVertices.slice(1)],
      [{...base.subdLimitVertices[0],position:[NaN,0,0]},...base.subdLimitVertices.slice(1)]];
    for(const rows of invalid){
      const cache=projectKernelBodyDisplayV2("cage",{...base,subdLimitVertices:rows})!;
      expect(cache.subdLimitVertices).toBeUndefined();
      expect(cache.topologyVertices).toEqual(base.topologyVertices);
      expect(rayPick(cache)).toBeUndefined();
    }
    const ordinary=projectKernelBodyDisplayV2("body",{...base,bodyClass:undefined})!;
    expect(ordinary.subdLimitVertices).toBeUndefined();
  });
});
