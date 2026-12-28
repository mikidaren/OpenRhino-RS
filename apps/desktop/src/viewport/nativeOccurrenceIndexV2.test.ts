import {describe,expect,it} from "vitest";
import * as THREE from "three";
import {NativeOccurrenceIndexV2,type NativeOccurrenceV2} from "./nativeOccurrenceIndexV2";

const matrix=(x:number,y=0,z=0)=>new THREE.Matrix4().makeTranslation(x,y,z);
const leaf=(n:number,geometry:THREE.BufferGeometry,transform=matrix((n%100)*3,Math.floor(n/100)*3)):NativeOccurrenceV2=>({
  instanceId:"root-"+n,instancePath:["root-"+n],objectId:"prototype",geometry,transform,
});
describe("native occurrence spatial index",()=>{
  it("indexes ten thousand shared prototype leaves and resolves an isolated high-ID ray",()=>{
    const geometry=new THREE.BoxGeometry(1,1,1);
    const rows=Array.from({length:10_000},(_,i)=>leaf(i,geometry));
    const index=new NativeOccurrenceIndexV2(rows);
    expect(index.size).toBe(10_000);
    const target=rows[9999];
    const candidates=index.queryRay(new THREE.Ray(new THREE.Vector3(297,297,10),new THREE.Vector3(0,0,-1)),0);
    expect(candidates.map(c=>c.instanceId)).toEqual([target.instanceId]);
    expect(candidates[0].geometry).toBe(geometry);
    const proxy=new THREE.Mesh(geometry,new THREE.MeshBasicMaterial());
    proxy.matrixAutoUpdate=false;
    proxy.matrix.copy(candidates[0].transform);
    proxy.updateMatrixWorld(true);
    const raycaster=new THREE.Raycaster(new THREE.Vector3(297,297,10),new THREE.Vector3(0,0,-1));
    expect(raycaster.intersectObject(proxy)[0].point.toArray()).toEqual([297,297,.5]);
    proxy.material.dispose();
    expect(index.bounds()?.max.toArray()).toEqual([297.5,297.5,.5]);
    geometry.dispose();
  });
  it("keeps unchanged occurrence identity and prototype while refitting/removing/inserting a slot",()=>{
    const geometry=new THREE.BoxGeometry(1,1,1);
    const rows=Array.from({length:10_000},(_,i)=>leaf(i,geometry));
    const index=new NativeOccurrenceIndexV2(rows);
    const old=index.get(rows[20])!;
    const moved=leaf(99,geometry,matrix(500,200,0));
    expect(index.upsert(moved)).toBe(true);
    expect(index.get(rows[20])).toBe(old);
    expect(index.get(rows[20])!.geometry).toBe(geometry);
    expect(index.queryBox(new THREE.Box3().setFromCenterAndSize(new THREE.Vector3(297,0,0),new THREE.Vector3(1,1,1)))).toEqual([]);
    const ray = new THREE.Ray(new THREE.Vector3(500,200,5), new THREE.Vector3(0,0,-1));
    expect(index.queryRay(ray,0).map(r=>r.instanceId)).toEqual(["root-99"]);
    expect(index.remove(moved)).toBe(true);
    expect(index.queryRay(ray,0)).toEqual([]);
    expect(index.upsert(moved)).toBe(true);
    expect(index.queryRay(ray,0).map(r=>r.instanceId)).toEqual(["root-99"]);
    expect(index.upsert(moved)).toBe(false);
    expect(index.size).toBe(10_000);
    geometry.dispose();
  });
  it("handles nested identities, conservative transformed bounds and stable candidate ordering",()=>{
    const geometry=new THREE.BoxGeometry(2,2,2);
    const shear=new THREE.Matrix4().set(1,1,0,1,0,2,0,0,0,0,-1,0,0,0,0,1);
    const a={...leaf(1,geometry,shear),instancePath:["root-1","child-a"]};
    const b={...a,instancePath:["root-1","child-b"]};
    const index=new NativeOccurrenceIndexV2([a,b]);
    expect(index.size).toBe(2);
    const frustum=new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().makeOrthographic(-4,4,4,-4,-4,4));
    expect(index.queryFrustum(frustum).map(r=>r.instancePath)).toEqual([a.instancePath,b.instancePath]);
    const ray=new THREE.Ray(new THREE.Vector3(3.25,1,5),new THREE.Vector3(0,0,-1));
    expect(index.queryRay(ray,0)).toEqual([]);
    expect(index.queryRay(ray,.25).map(r=>r.instancePath)).toEqual([a.instancePath,b.instancePath]);
    index.remove(a);
    expect(index.get(b)?.instancePath).toEqual(b.instancePath);
    geometry.dispose();
  });
});
