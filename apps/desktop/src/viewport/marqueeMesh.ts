import * as THREE from "three";
import type { MarqueeMeshLike,MarqueeRect } from "./marqueeSelect";
import type { PaneRect } from "./osnap";

/** Clip only ambiguous crossing triangles. This also detects a small marquee
 * entirely inside a large glass pane, or one straddling the camera near plane. */
export function triangleCrossesFrustum(a:THREE.Vector3,b:THREE.Vector3,c:THREE.Vector3,planes:THREE.Plane[]) {
  let points=[a,b,c];
  for (const plane of planes) {
    if (points.every(p=>plane.distanceToPoint(p)>=0)) continue;
    const clipped:THREE.Vector3[]=[];
    let prev=points[points.length-1]!,d0=plane.distanceToPoint(prev);
    for (const next of points) {
      const d1=plane.distanceToPoint(next);
      if ((d0<0)!==(d1<0)) clipped.push(prev.clone().lerp(next,d0/(d0-d1)));
      if (d1>=0) clipped.push(next);
      prev=next; d0=d1;
    }
    if (!clipped.length) return false;
    points=clipped;
  }
  return true;
}

/** Construct a cropped camera frustum once per release. Its planes are
 * transformed into object coordinates; the existing scene buffers stay intact. */
export function meshMarqueeTest(camera:THREE.Camera,pane:PaneRect,r:MarqueeRect) {
  const view=marqueeProjection(camera,pane,r);
  if (!view) return ()=>false;
  const matrix=new THREE.Matrix4(),frustum=new THREE.Frustum();
  const a=new THREE.Vector3(),b=new THREE.Vector3(),c=new THREE.Vector3();
  return ({object,box}:MarqueeMeshLike,presentationMasked=false)=>{
    if ((!object.visible&&!presentationMasked) || box.isEmpty()) return false;
    object.updateWorldMatrix(true,false);
    frustum.setFromProjectionMatrix(matrix.multiplyMatrices(view,object.matrixWorld));
    if (!frustum.intersectsBox(box)) return false;
    const inside=frustum.planes.every(p=>p.distanceToPoint(a.set(
      p.normal.x>=0 ? box.min.x : box.max.x,
      p.normal.y>=0 ? box.min.y : box.max.y,
      p.normal.z>=0 ? box.min.z : box.max.z,
    ))>=0);
    if (inside) return true;
    if (!(object instanceof THREE.Mesh)) return !r.windowSelect;
    const geo=object.geometry as THREE.BufferGeometry;
    const pos=geo.getAttribute("position"),index=geo.index;
    if (!pos) return false;
    const length=index?.count ?? pos.count;
    const load=(out:THREE.Vector3,i:number)=>out.fromBufferAttribute(pos,index?index.getX(i):i);
    faces: for (let i=0;i+2<length;i+=3) {
      load(a,i); load(b,i+1); load(c,i+2);
      if (r.windowSelect) {
        if (!frustum.containsPoint(a) || !frustum.containsPoint(b) || !frustum.containsPoint(c)) return false;
      } else {
        // Test A once. A shared outside plane rejects the entire face,
        // without repeating point-in-frustum checks for distant triangles.
        let aInside = true;
        for (const plane of frustum.planes) {
          if (plane.distanceToPoint(a) < 0) {
            aInside = false;
            if (plane.distanceToPoint(b) < 0 && plane.distanceToPoint(c) < 0) continue faces;
          }
        }
        if (aInside || frustum.containsPoint(b) || frustum.containsPoint(c)) return true;
        if (triangleCrossesFrustum(a,b,c,frustum.planes)) return true;
      }
    }
    return r.windowSelect && length>=3;
  };
}

/** Same cropped view and depth range for mesh and curve selection. */
export function marqueeProjection(camera: THREE.Camera, pane: PaneRect, r: MarqueeRect) {
  if (pane.width<=0 || pane.height<=0) return null;
  let left=Math.max(pane.left,r.left),right=Math.min(pane.left+pane.width,r.right);
  let top=Math.max(pane.top,r.top),bottom=Math.min(pane.top+pane.height,r.bottom);
  let w=right-left,h=bottom-top;
  if (w<0 || h<0 || (w===0 && h===0)) return null;
  if(w===0){left-=0.5;right+=0.5;w=1;}
  if(h===0){top-=0.5;bottom+=0.5;h=1;}
  camera.updateMatrixWorld();
  return new THREE.Matrix4().set(
    pane.width/w,0,0,(pane.width+2*pane.left-left-right)/w,
    0,pane.height/h,0,(top+bottom-pane.height-2*pane.top)/h,
    0,0,1,0, 0,0,0,1,
  ).multiply(camera.projectionMatrix).multiply(camera.matrixWorldInverse);
}
