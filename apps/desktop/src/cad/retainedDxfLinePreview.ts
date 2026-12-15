import {
  Color, Float32BufferAttribute, Group, InstancedBufferAttribute,
  InstancedBufferGeometry, LineSegments, ShaderMaterial, SRGBColorSpace,
} from "three";
import { retainedReferenceBounds, type DxfLineReference } from "./retainedDxfLines";

type Placement = DxfLineReference["placements"][number];
type Frame = Placement["affine"];
type Point = [number, number, number];
type LeafBatch = { layer:number; positions:Float32BufferAttribute; maxX:number; maxY:number };
type DrawBatch = { leaf:LeafBatch; layer:number; instances:number; written:number; geometry?:InstancedBufferGeometry };
const MAX_BYTES=32*1024*1024, MAX_VISITS=1_000_000, MAX_BATCHES=4_096;
// A single floating origin supports building-scale fixtures. Large extents
// need spatial rebasing rather than silently shifting linework.
const MAX_GPU_TERM=8_192;

function compose([a,b,c,d,x,y,s,z]:Frame, [A,B,C,D,X,Y,S,Z]:Frame):Frame {
  return [a*A+c*B,b*A+d*B,a*C+c*D,b*C+d*D,a*X+c*Y+x,b*X+d*Y+y,s*S,s*Z+z];
}

const vertexShader=`
attribute vec4 affineXY;
attribute vec3 relativeOffset;
void main() {
  vec2 xy=vec2(affineXY.x*position.x+affineXY.z*position.y,affineXY.y*position.x+affineXY.w*position.y);
  gl_Position=projectionMatrix*modelViewMatrix*vec4(vec3(xy,0.0)+relativeOffset,1.0);
}
`;
const fragmentShader=`
uniform vec3 strokeColor;
void main() {
  gl_FragColor=vec4(strokeColor,1.0);
  #include <colorspace_fragment>
}
`;

/** Detached proof: one local position buffer per definition/source layer plus
 * seven floats per visible occurrence and layer. No authored scene members. */
export function buildRetainedDxfLinePreview(ref:DxfLineReference) {
  const group=new Group(), bounds=retainedReferenceBounds(ref);
  const origin:Point=bounds ? bounds.min.map((lo,i)=>lo/2+bounds.max[i]/2) as Point : [0,0,0];
  group.position.set(...origin);
  const visible=(id:number)=>!ref.layers[id].hidden && !ref.layers[id].frozen;
  const selected=ref.includeLayers ? new Set(ref.includeLayers) : null;
  const layer0=ref.layers.findIndex(l=>l.name==="0");
  const resolve=(layer:number,owner:number)=>layer===layer0 ? owner : layer;
  let physicalPositionBytes=0;
  const leaves=ref.definitions.map(def=>{
    const perLayer=new Map<number,number[]>();
    for (const stroke of def.strokes) {
      const xyz=perLayer.get(stroke.layer) ?? [];
      const xy=stroke.xy;
      const add=(i:number,j:number)=>{
        physicalPositionBytes+=6*Float32Array.BYTES_PER_ELEMENT;
        if (physicalPositionBytes>MAX_BYTES) throw Error("Retained preview unique position storage limit");
        xyz.push(xy[i],xy[i+1],0,xy[j],xy[j+1],0);
      };
      for (let i=2;i<xy.length;i+=2) add(i-2,i);
      if (stroke.closed) add(xy.length-2,0);
      perLayer.set(stroke.layer,xyz);
    }
    return [...perLayer.entries()].map(([layer,xyz]):LeafBatch=>{
      let maxX=0,maxY=0;
      for (let i=0;i<xyz.length;i+=3) {
        maxX=Math.max(maxX,Math.abs(xyz[i]));
        maxY=Math.max(maxY,Math.abs(xyz[i+1]));
      }
      return {layer,maxX,maxY,positions:new Float32BufferAttribute(xyz,3)};
    });
  });
  const batches=new Map<string,DrawBatch>();
  const walk=(callback:(def:number,leaf:LeafBatch,layer:number,frame:Frame)=>void)=>{
    let visits=0;
    function place(p:Placement, owner:number, frame:Frame) {
      if (++visits>MAX_VISITS) throw Error("Retained preview occurrence work limit");
      if (!visible(owner)) return;
      const id=p.definition;
      for (const leaf of leaves[id]) {
        const layer=resolve(leaf.layer,owner);
        if (visible(layer) && (!selected || selected.has(layer))) callback(id,leaf,layer,frame);
      }
      for (const child of ref.definitions[id].children) place(child,resolve(child.layer,owner),compose(frame,child.affine));
    }
    for (const root of ref.placements) place(root,root.layer,root.affine);
  };
  const key=(definition:number,source:number,effective:number)=>definition+":"+source+":"+effective;
  let instanceCount=0,positionBytes=0,instanceBytes=0,uniqueSegments=0;
  walk((def,leaf,layer,[a,b,c,d,x,y,,z])=>{
    const local=[Math.abs(a)*leaf.maxX+Math.abs(c)*leaf.maxY+Math.abs(x-origin[0]),
      Math.abs(b)*leaf.maxX+Math.abs(d)*leaf.maxY+Math.abs(y-origin[1]),Math.abs(z-origin[2])];
    const scalars=[a,b,c,d,leaf.maxX,leaf.maxY];
    if (local.some(n=>!Number.isFinite(n) || n>MAX_GPU_TERM) || scalars.some(n=>!Number.isFinite(Math.fround(n)))) {
      throw Error("Retained preview requires spatial rebasing");
    }
    const label=key(def,leaf.layer,layer);
    let batch=batches.get(label);
    if (!batch) {
      if (batches.size===MAX_BATCHES) throw Error("Retained preview draw-batch limit");
      batch={leaf,layer,instances:0,written:0};
      batches.set(label,batch);
    }
    batch.instances++;
    instanceCount++;
    instanceBytes+=7*Float32Array.BYTES_PER_ELEMENT;
    if (instanceBytes>MAX_BYTES) throw Error("Retained preview instance storage limit");
  });
  for (const leaf of new Set([...batches.values()].map(batch=>batch.leaf))) {
    uniqueSegments+=leaf.positions.count/2;
    positionBytes+=leaf.positions.array.byteLength;
  }
  if (positionBytes+instanceBytes>MAX_BYTES) throw Error("Retained preview buffer storage limit");

  const resources:{geometry:InstancedBufferGeometry; material:ShaderMaterial}[]=[];
  for (const batch of batches.values()) {
    const geometry=new InstancedBufferGeometry();
    geometry.setAttribute("position",batch.leaf.positions);
    geometry.setAttribute("affineXY",new InstancedBufferAttribute(new Float32Array(batch.instances*4),4));
    geometry.setAttribute("relativeOffset",new InstancedBufferAttribute(new Float32Array(batch.instances*3),3));
    geometry.instanceCount=batch.instances;
    batch.geometry=geometry;
    const [r,g,b]=ref.layers[batch.layer].color;
    const material=new ShaderMaterial({vertexShader,fragmentShader,toneMapped:false,
      uniforms:{strokeColor:{value:new Color().setRGB(r/255,g/255,b/255,SRGBColorSpace)}}});
    const object=new LineSegments(geometry,material);
    // LineSegments.raycast does not apply our instance transforms.
    object.raycast=()=>{};
    object.frustumCulled=false;
    group.add(object);
    resources.push({geometry,material});
  }
  walk((def,leaf,layer,[a,b,c,d,x,y,,z])=>{
    const batch=batches.get(key(def,leaf.layer,layer))!;
    const i=batch.written++;
    batch.geometry!.getAttribute("affineXY").setXYZW(i,a,b,c,d);
    batch.geometry!.getAttribute("relativeOffset").setXYZ(i,x-origin[0],y-origin[1],z-origin[2]);
  });
  return {group,origin,metrics:{drawBatches:batches.size,instanceCount,uniqueSegments,positionBytes,instanceBytes},
    dispose() {
      group.removeFromParent();
      group.clear();
      for (const {geometry,material} of resources) { geometry.dispose(); material.dispose(); }
    }};
}
