import * as THREE from "three";
import {expect,it} from "vitest";
import {buildGumballSnapshot} from "./gumball";
import {createGumballCopyPreview} from "./gumballCopyPreview";
it("keeps the render source stationary and removes a real non-pickable fade clone on cancel/release",()=>{
  const root=new THREE.Group(), pivot=new THREE.Object3D();
  const mesh=new THREE.Mesh(new THREE.BoxGeometry(),new THREE.MeshBasicMaterial());
  root.add(mesh);
  const snapshot=buildGumballSnapshot({mode:"translate",pivot,pickedMeshes:[{id:"source",object:mesh}],pickedCurves:[]});
  const stage=createGumballCopyPreview();
  pivot.position.x=3;
  stage.show(pivot,snapshot);
  const ghost=root.children[1] as THREE.Mesh;
  expect(mesh.position.x).toBe(0);
  expect(ghost.position.x).toBe(3);
  expect((ghost.material as THREE.Material).opacity).toBeLessThan(1);
  const hits:THREE.Intersection[]=[];
  ghost.raycast(new THREE.Raycaster(new THREE.Vector3(3,0,5),new THREE.Vector3(0,0,-1)),hits);
  expect(hits).toEqual([]);
  stage.clear();
  expect(root.children).toEqual([mesh]);
  expect(mesh.position.x).toBe(0);
});

it("packs large native root ghosts once without dropping mixed triangles, curves, points or affine Block descendants",()=>{
  const scene=new THREE.Scene(), parent=new THREE.Group(), pivot=new THREE.Object3D();
  scene.add(parent,pivot);
  const geom=new THREE.BufferGeometry()
    .setAttribute("position",new THREE.Float32BufferAttribute([0,0,0,1,0,0,0,1,0],3))
    .setAttribute("normal",new THREE.Float32BufferAttribute([0,0,1,0,0,1,0,0,1],3)).setIndex([0,1,2]);
  const wireGeo=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([0,0,0,.5,.25,1,1,0,0],3));
  const pointGeo=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([0,0,0],3));
  const material=new THREE.MeshStandardMaterial({color:0xffd43b,side:THREE.DoubleSide});
  const wireMat=new THREE.LineBasicMaterial({color:0xffd43b});
  const roots:THREE.Object3D[]=[];
  for(let i=0;i<48;i++){
    const base=new THREE.Group();base.position.set(1e6+(i%8)*.1,2e6+Math.floor(i/8)*.2,.4);
    const box=new THREE.Mesh(geom,material);const wire=new THREE.Line(wireGeo,wireMat);
    const point=new THREE.Points(pointGeo,new THREE.PointsMaterial({color:0xffd43b,size:6,sizeAttenuation:false}));
    const occurrence=new THREE.Group();occurrence.position.set(1,.5,.2);occurrence.scale.set(-1,1.5,1);
    occurrence.add(box,wire,point);base.add(occurrence);parent.add(base);roots.push(base);
  }
  scene.updateMatrixWorld(true);
  const snapshot=buildGumballSnapshot({mode:"scale",pivot,pickedMeshes:roots.map((object,i)=>({id:String(i),object})),pickedCurves:[]});
  const start=roots.map(o=>o.matrix.clone()),stage=createGumballCopyPreview();
  const collect=(sources:THREE.Object3D[],delta=new THREE.Matrix4())=>{
    const out:{triangle:string[];segment:string[];point:string[]}={triangle:[],segment:[],point:[]};
    const key=(p:THREE.Vector3)=>p.toArray().map(n=>n.toFixed(4)).join(",");
    for(const source of sources)source.traverseVisible(o=>{
      if(!(o instanceof THREE.Mesh||o instanceof THREE.Line||o instanceof THREE.Points))return;
      const g=o.geometry,p=g.getAttribute("position"),index=g.index,n=index?.count??p.count;
      const get=(i:number)=>key(new THREE.Vector3().fromBufferAttribute(p,index?index.getX(i):i).applyMatrix4(o.matrixWorld).applyMatrix4(delta));
      if(o instanceof THREE.Mesh)for(let i=0;i<n;i+=3)out.triangle.push([get(i),get(i+1),get(i+2)].sort().join("|"));
      else if(o instanceof THREE.Points)for(let i=0;i<n;i++)out.point.push(get(i));
      else for(let i=0;i+1<n;i+=o instanceof THREE.LineSegments?2:1)out.segment.push([get(i),get(i+1)].sort().join("|"));
    });
    return {triangle:out.triangle.sort(),segment:out.segment.sort(),point:out.point.sort()};
  };
  pivot.position.set(4,-3,2);pivot.scale.set(1.25,.8,1.5);pivot.quaternion.setFromAxisAngle(new THREE.Vector3(0,0,1),.2);pivot.updateMatrixWorld(true);
  stage.show(pivot,snapshot,true);scene.updateMatrixWorld(true);
  const ghosts=parent.children.filter(o=>!roots.includes(o));const drawables:THREE.Object3D[]=[];
  for(const ghost of ghosts)ghost.traverse(o=>{if(o instanceof THREE.Mesh||o instanceof THREE.Line||o instanceof THREE.Points)drawables.push(o);});
  expect(drawables.length).toBeLessThan(12);
  expect(collect(ghosts)).toEqual(collect(roots,pivot.matrixWorld));
  expect(roots.map(o=>o.matrix)).toEqual(start);
  const identities=drawables.map(o=>[(o as THREE.Mesh).geometry.uuid,(o as THREE.Mesh).material]);
  const sourceMaterialSet=new Set([material,wireMat,...roots.map(o=>(o.children[0].children[2] as THREE.Points).material)]);
  expect(drawables.every(o=>!sourceMaterialSet.has((o as THREE.Mesh).material as THREE.Material))).toBe(true);
  for(const o of drawables){
    const hit:THREE.Intersection[]=[];o.raycast(new THREE.Raycaster(new THREE.Vector3(0,0,5),new THREE.Vector3(0,0,-1)),hit);
    expect(hit).toEqual([]);expect(((o as THREE.Mesh).material as THREE.Material).opacity).toBeCloseTo(.42);
  }
  pivot.position.set(-2,1,3);pivot.updateMatrixWorld(true);stage.show(pivot,snapshot,true);scene.updateMatrixWorld(true);
  expect(drawables.map(o=>[(o as THREE.Mesh).geometry.uuid,(o as THREE.Mesh).material])).toEqual(identities);
  expect(collect(ghosts)).toEqual(collect(roots,pivot.matrixWorld));
  const disposed=new Set<string>();for(const o of drawables)(o as THREE.Mesh).geometry.addEventListener("dispose",()=>disposed.add((o as THREE.Mesh).geometry.uuid));
  let sourceDisposed=false;for(const g of [geom,wireGeo,pointGeo])g.addEventListener("dispose",()=>sourceDisposed=true);
  stage.clear();expect(parent.children).toEqual(roots);expect(sourceDisposed).toBe(false);
  expect(disposed.size).toBe(new Set(drawables.map(o=>(o as THREE.Mesh).geometry.uuid)).size);
});

it("keeps the exact rendered fallback for large native roots with special material/geometry instead of losing them",()=>{
  const parent=new THREE.Group(),pivot=new THREE.Object3D(),source=new THREE.BoxGeometry(),material=new THREE.MeshStandardMaterial();
  const roots=Array.from({length:40},(_,i)=>{
    // A mapped, non-native style needs its existing clone; the optimized
    // plain-native branch must not silently strip its UV/material properties.
    const mesh=new THREE.Mesh(source,i===0?new THREE.MeshBasicMaterial({map:new THREE.Texture()}):material);
    mesh.position.set(i*.1,0,0);parent.add(mesh);return mesh;
  });
  const snap=buildGumballSnapshot({mode:"translate",pivot,pickedMeshes:roots.map((object,i)=>({id:String(i),object})),pickedCurves:[]});
  pivot.position.x=1;const stage=createGumballCopyPreview();stage.show(pivot,snap,true);
  const sourceRoots=new Set<THREE.Object3D>(roots);const extras=parent.children.filter(o=>!sourceRoots.has(o));
  const matching=extras.flatMap(o=>{const rows:THREE.Mesh[]=[];o.traverse(c=>{if(c instanceof THREE.Mesh&&c.geometry===source&&c.material instanceof THREE.MeshBasicMaterial)rows.push(c);});return rows;});
  expect(matching.length).toBe(1);expect((matching[0]!.material as THREE.MeshBasicMaterial).map).toBe((roots[0].material as THREE.MeshBasicMaterial).map);
  stage.clear();expect(parent.children).toEqual(roots);
});
