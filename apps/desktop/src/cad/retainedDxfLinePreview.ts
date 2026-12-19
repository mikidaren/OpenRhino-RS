import {
  BufferAttribute, Color, Group, InstancedBufferAttribute,
  InstancedBufferGeometry, LineSegments, ShaderMaterial, SRGBColorSpace,
} from "three";
import { referenceStrokeContrast } from "./referenceStrokeContrast";
import type { DxfLineReference } from "./retainedDxfLineGraph";
import { inspectRetainedDxfLinePreview, type LeafBatch } from "./retainedDxfLineLayout";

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

function segmentPositions(leaf:LeafBatch) {
  const xyz=new Float32Array(leaf.segmentCount*6);
  let out=0;
  for (const {xy,closed} of leaf.strokes) {
    const add=(i:number,j:number)=>{
      xyz[out++]=xy[i]; xyz[out++]=xy[i+1]; out++;
      xyz[out++]=xy[j]; xyz[out++]=xy[j+1]; out++;
    };
    for (let i=2;i<xy.length;i+=2) add(i-2,i);
    if (closed) add(xy.length-2,0);
  }
  return new BufferAttribute(xyz,3);
}

/** Detached display; a unique vertex buffer per definition/source layer. */
export function buildRetainedDxfLinePreview(ref:DxfLineReference) {
  const {origin,batches,walk,key,metrics}=inspectRetainedDxfLinePreview(ref);
  const group=new Group();
  group.position.set(...origin);
  const resources:{geometry:InstancedBufferGeometry; material:ShaderMaterial}[]=[];
  const positions=new Map<LeafBatch,BufferAttribute>(), instances=new Map<string,{written:number;geometry:InstancedBufferGeometry}>();
  for (const [label,batch] of batches) {
    const geometry=new InstancedBufferGeometry();
    let position=positions.get(batch.leaf);
    if (!position) { position=segmentPositions(batch.leaf); positions.set(batch.leaf,position); }
    geometry.setAttribute("position",position);
    geometry.setAttribute("affineXY",new InstancedBufferAttribute(new Float32Array(batch.instances*4),4));
    geometry.setAttribute("relativeOffset",new InstancedBufferAttribute(new Float32Array(batch.instances*3),3));
    geometry.instanceCount=batch.instances;
    instances.set(label,{written:0,geometry});
    const [r,g,b]=ref.layers[batch.layer].color;
    const original=new Color().setRGB(r/255,g/255,b/255,SRGBColorSpace);
    const neutral=Math.max(r,g,b)-Math.min(r,g,b)<=12;
    const material=new ShaderMaterial({vertexShader,fragmentShader,toneMapped:false,
      uniforms:{strokeColor:{value:original.clone()}}});
    const object=new LineSegments(geometry,material);
    if (neutral) {
      let br=NaN,bg=NaN,bb=NaN;
      object.onBeforeRender=(_renderer,scene)=>{
        const backdrop=scene.background;
        const uniform=material.uniforms.strokeColor.value as Color;
        if (!(backdrop instanceof Color)) {
          if (Number.isNaN(br)) return;
          br=NaN;
          uniform.copy(original);
        } else if (backdrop.r!==br || backdrop.g!==bg || backdrop.b!==bb) {
          br=backdrop.r;bg=backdrop.g;bb=backdrop.b;
          uniform.copy(referenceStrokeContrast(original,backdrop,true));
        } else return;
        // Three may reuse the same program across adjacent preview batches.
        material.uniformsNeedUpdate=true;
      };
    }
    // LineSegments.raycast does not apply our instance transforms.
    object.raycast=()=>{};
    object.frustumCulled=false;
    group.add(object);
    resources.push({geometry,material});
  }
  walk((def,leaf,layer,[a,b,c,d,x,y,,z])=>{
    const batch=instances.get(key(def,leaf.layer,layer))!;
    const i=batch.written++;
    batch.geometry.getAttribute("affineXY").setXYZW(i,a,b,c,d);
    batch.geometry.getAttribute("relativeOffset").setXYZ(i,x-origin[0],y-origin[1],z-origin[2]);
  });
  return {group,origin,metrics,
    dispose() {
      group.removeFromParent();
      group.clear();
      for (const {geometry,material} of resources) { geometry.dispose(); material.dispose(); }
    }};
}
