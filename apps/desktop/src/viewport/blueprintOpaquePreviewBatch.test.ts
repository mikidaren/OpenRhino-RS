import {describe,expect,it,vi} from "vitest";
import * as T from "three";
import {blueprintOpaquePreviewBatch} from "./blueprintOpaquePreviewBatch";

function fixture(){
  const model=new T.Group(), camera=new T.PerspectiveCamera();
  const sources=Array.from({length:128},(_,i)=>{
    const geometry=new T.BufferGeometry();
    geometry.setAttribute("position",new T.Float32BufferAttribute([0,0,i/16,1,0,i/16,0,1,i/16],3));
    geometry.setAttribute("normal",new T.Float32BufferAttribute([0,0,1,0,0,1,0,0,1],3));
    geometry.setIndex([0,1,2]);
    const body=new T.Mesh(geometry,new T.MeshStandardMaterial({color:0x526a77}));
    const edge=new T.LineSegments(new T.BufferGeometry(),new T.LineBasicMaterial({transparent:true,opacity:.85}));
    body.userData.meshId="native-"+i;
    body.add(edge);
    model.add(body);
    return {body,edge};
  });
  const batch=blueprintOpaquePreviewBatch(model);
  batch.replace(sources.map(s=>s.body));
  return {model,camera,sources,batch};
}

describe("Blueprint opaque preview draw",()=>{
  it("combines exact vertex data while leaving every original transparent edge in the draw traversal",()=>{
    const {model,camera,sources,batch}=fixture();
    batch.draw(camera,true,()=>{
      const traversed:T.Object3D[]=[];
      model.traverseVisible(o=>{if(o.layers.test(camera.layers))traversed.push(o);});
      const fills=traversed.filter(o=>o instanceof T.Mesh);
      expect(fills.length).toBeLessThan(sources.length);
      expect(traversed.filter(o=>o instanceof T.LineSegments)).toEqual(sources.map(s=>s.edge));
      for(const attribute of ["position","normal"]){
        expect(fills.flatMap(o=>Array.from(o.geometry.getAttribute(attribute).array))).toEqual(
          sources.flatMap(s=>Array.from(s.body.geometry.getAttribute(attribute).array)));
      }
      const playedTriangles=fills.flatMap(o=>{
        const pos=o.geometry.getAttribute("position");
        return Array.from(o.geometry.index!.array,j=>[pos.getX(j),pos.getY(j),pos.getZ(j)]);
      });
      expect(playedTriangles).toEqual(sources.flatMap(s=>{
        const pos=s.body.geometry.getAttribute("position");
        return Array.from(s.body.geometry.index!.array,j=>[pos.getX(j),pos.getY(j),pos.getZ(j)]);
      }));
    });
    expect(model.children).toEqual(sources.map(s=>s.body));
    expect(sources.every(s=>s.body.layers.mask===1)).toBe(true);
    model.updateMatrixWorld();
    const ray=new T.Raycaster(new T.Vector3(.25,.25,12),new T.Vector3(0,0,-1));
    expect(ray.intersectObjects(sources.map(s=>s.body),false)[0].object.userData.meshId).toBe("native-127");
  });

  it("keeps fallback sources and restores everything if a draw throws",()=>{
    const {model,camera,sources,batch}=fixture();
    const unsupported=sources[35].body;
    unsupported.material.transparent=true;
    sources[65].body.position.x=14;
    batch.draw(camera,true,()=>{
      expect(unsupported.layers.test(camera.layers)).toBe(true);
      expect(sources[65].body.layers.test(camera.layers)).toBe(true);
    });
    expect(()=>batch.draw(camera,true,()=>{throw new Error("draw failed");})).toThrow("draw failed");
    expect(model.children).toEqual(sources.map(s=>s.body));
    expect(sources.every(s=>s.body.layers.mask===1)).toBe(true);
    sources[100].body.material.clippingPlanes=[new T.Plane(new T.Vector3(0,0,1),-.1)];
    batch.draw(camera,true,()=>expect(sources[100].body.layers.mask).toBe(1));
    batch.draw(camera,false,()=>expect(model.children).toEqual(sources.map(s=>s.body)));
  });

  it("honors changed LOD visibility and shadow state across reused panes",()=>{
    const {model,camera,sources,batch}=fixture();
    model.position.set(11,-13,7);
    batch.draw(camera,true,()=>{
      const proxies=model.children.slice(sources.length);
      expect(proxies.length).toBeGreaterThan(0);
      expect(proxies.every(o=>o.matrixWorld.elements[12]===11)).toBe(true);
    });
    sources[0].body.visible=false;
    sources[1].body.castShadow=true;
    batch.draw(camera,true,()=>{
      expect(sources[0].body.layers.mask).toBe(1);
      expect(sources[1].body.layers.mask).toBe(1);
      expect(sources[0].body.visible).toBe(false);
      expect(sources[1].body.castShadow).toBe(true);
    });
  });

  it("retiring a batch disposes only the derived buffers and maintains clipped originals",()=>{
    const {model,camera,sources,batch}=fixture();
    const original=vi.spyOn(sources[0].body.geometry,"dispose");
    const material=vi.spyOn(sources[0].body.material,"dispose");
    const disposed:{calls:number}[]=[];
    batch.draw(camera,true,()=>{
      for(const child of model.children.slice(sources.length)) {
        if(child instanceof T.Mesh){
          const receipt={calls:0};
          child.geometry.addEventListener("dispose",()=>receipt.calls++);
          disposed.push(receipt);
        }
      }
    });
    expect(disposed.length).toBeGreaterThan(0);
    batch.replace([]);
    expect(disposed.every(receipt=>receipt.calls===1)).toBe(true);
    expect(original).not.toHaveBeenCalled();
    expect(material).not.toHaveBeenCalled();
    sources[0].body.material.clippingPlanes=[new T.Plane(new T.Vector3(0,0,1),-.1)];
    batch.draw(camera,true,()=>expect(model.children).toEqual(sources.map(s=>s.body)));
  });
});
