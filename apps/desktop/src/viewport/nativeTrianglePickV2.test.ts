import * as T from "three";
import {afterEach,expect,it,vi} from "vitest";
import {mountNativeTrianglePickV2} from "./nativeTrianglePickV2";

afterEach(()=>vi.unstubAllGlobals());
function idle(){
  const queue=new Map<number,IdleRequestCallback>();let id=0;
  const request=vi.fn((callback:IdleRequestCallback)=>{queue.set(++id,callback);return id;});
  const cancel=vi.fn((n:number)=>queue.delete(n));
  vi.stubGlobal("requestIdleCallback",request);vi.stubGlobal("cancelIdleCallback",cancel);
  return {queue,request,cancel,flush(){let turns=0;while(queue.size){expect(++turns).toBeLessThan(5000);const [n,cb]=queue.entries().next().value!;queue.delete(n);let calls=0;cb({didTimeout:false,timeRemaining:()=>++calls<12?10:0});}return turns;}};
}
const ray=(x=0,y=0)=>new T.Raycaster(new T.Vector3(x,y,30),new T.Vector3(0,0,-1),0,100);
const signature=(hits:T.Intersection[])=>hits.map(h=>({point:h.point.toArray(),faceIndex:h.faceIndex,distance:h.distance,face:h.face,normal:h.normal?.toArray(),uv:h.uv?.toArray()}));
function pair(){
  const g=new T.SphereGeometry(10,80,40);
  g.clearGroups();
  const mat=new T.MeshBasicMaterial({side:T.DoubleSide}),plain=new T.Mesh<T.BufferGeometry,T.Material|T.Material[]>(g,mat),candidate=new T.Mesh<T.BufferGeometry,T.Material|T.Material[]>(g,mat);
  plain.updateMatrixWorld();candidate.updateMatrixWorld();return {g,plain,candidate,mat};
}

it("never replaces the ordinary picker for a 12-triangle box",()=>{
  const a=idle(),mesh=new T.Mesh(new T.BoxGeometry(),new T.MeshBasicMaterial());const original=mesh.raycast;
  mountNativeTrianglePickV2(mesh);expect(mesh.raycast).toBe(original);expect(a.request).not.toHaveBeenCalled();
});
it("builds only after two actual hits, slices the work, and preserves every sorted original triangle ordinal including ties and clipped rear hits",()=>{
  const a=idle(),{g,plain,candidate,mat}=pair();const index=Array.from(g.index!.array),position=Array.from(g.getAttribute("position").array),draw={...g.drawRange};
  mountNativeTrianglePickV2(candidate);
  const check=(r:T.Raycaster)=>{
    const before=r.intersectObject(plain,false),after=r.intersectObject(candidate,false);
    expect(signature(after)).toEqual(signature(before));expect(after.every(h=>h.object===candidate)).toBe(true);
    expect(after.find(h=>h.point.z<0)?.faceIndex).toBe(before.find(h=>h.point.z<0)?.faceIndex);
  };
  check(ray(50));expect(a.request).not.toHaveBeenCalled();
  check(ray(0));expect(a.request).not.toHaveBeenCalled();check(ray(.5));expect(a.queue.size).toBe(1);
  expect(a.flush()).toBeGreaterThan(1);
  const native=vi.spyOn(T.Mesh.prototype,"raycast");
  try {ray(.2,.1).intersectObject(candidate,false);expect((native.mock.instances as unknown as T.Mesh[]).some(m=>m!==candidate&&m.geometry!==g&&m.geometry.index===g.index)).toBe(true);} finally{native.mockRestore();}
  for(let y=-10;y<=10;y+=1.5)for(let x=-10;x<=10;x+=1.5)check(ray(x,y));
  for(const side of [T.FrontSide,T.BackSide,T.DoubleSide]){mat.side=side;for(const [near,far] of [[0,100],[22,40],[0,21],[29,100]]){const r=ray(0);r.near=near;r.far=far;check(r);}}
  mat.side=T.DoubleSide;mat.transparent=true;mat.opacity=.4;check(ray(0));
  expect(Array.from(g.index!.array)).toEqual(index);expect(Array.from(g.getAttribute("position").array)).toEqual(position);expect(g.drawRange).toEqual(draw);
  g.dispose();
});
it("reuses local triangle ordinals after rigid/affine placement; falls back on restricted drawRange, group materials and buffer replacement",()=>{
  const a=idle(),{g,plain,candidate,mat}=pair();mountNativeTrianglePickV2(candidate);
  ray().intersectObject(candidate,false);ray(.1).intersectObject(candidate,false);a.flush();const requests=a.request.mock.calls.length;
  for(const object of [plain,candidate]){object.position.set(1e8,-1e8,10);object.rotation.set(.2,.7,.1);object.scale.set(-1,2,.8);object.updateMatrixWorld(true);}
  const r=new T.Raycaster(new T.Vector3(1e8,-1e8,50),new T.Vector3(0,0,-1),3,80);
  const equal=()=>expect(signature(r.intersectObject(candidate,false))).toEqual(signature(r.intersectObject(plain,false)));
  equal();expect(a.request).toHaveBeenCalledTimes(requests);
  g.setDrawRange(3,300);equal();g.setDrawRange(0,Infinity);
  g.addGroup(0,900,0);g.addGroup(900,g.index!.count-900,1);plain.material=candidate.material=[mat,mat.clone()];equal();
  plain.material=candidate.material=mat;g.clearGroups();
  g.getAttribute("position").needsUpdate=true;equal();expect(a.request).toHaveBeenCalledTimes(requests);
  g.dispose();
});
it("cancels a pending index on disposal, retaining original pick behavior",()=>{
  const a=idle(),{g,plain,candidate}=pair();mountNativeTrianglePickV2(candidate);
  ray().intersectObject(candidate,false);ray(.1).intersectObject(candidate,false);expect(a.queue.size).toBe(1);
  g.dispose();expect(a.cancel).toHaveBeenCalledOnce();expect(a.queue.size).toBe(0);
  expect(signature(ray(.2).intersectObject(candidate,false))).toEqual(signature(ray(.2).intersectObject(plain,false)));
});
