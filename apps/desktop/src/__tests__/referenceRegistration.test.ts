import { expect,it,vi } from "vitest";
import { Raycaster,Scene,Texture,TextureLoader,Vector3 } from "three";
import { calibrateReference, translateReference } from "../components/ReferenceImagesPanel";
import { deserializeOpenRhinoProject,serializeOpenRhinoProjectStrict } from "../core/projectIO";
import { sanitizeReferenceImages,type ReferenceImage } from "../core/referenceImage";
import { createReferencePlanes } from "../viewport/referencePlanes";

// Tiny synthetic line drawings with different margins: plan PNG, elevation JPEG, mirrored side PNG.
const raster=[
  "iVBORw0KGgoAAAANSUhEUgAAACgAAAAUCAMAAADImI+JAAAABlBMVEX///8AAABVwtN+AAAAFklEQVQoz2NgGAWjgJ6AERsYaEeRBAASTAAWSk4rZwAAAABJRU5ErkJggg==",
  "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAMCAgICAgMCAgIDAwMDBAYEBAQEBAgGBgUGCQgKCgkICQkKDA8MCgsOCwkJDRENDg8QEBEQCgwSExIQEw8QEBD/wAALCAAeADwBAREA/8QAFgABAQEAAAAAAAAAAAAAAAAAAAYJ/8QAJhAAAQIFAgcBAQAAAAAAAAAAAAECAwQGBxIFExEUFRdYldUiMv/aAAgBAQAAPwDVMAAAAAAAAlK6o2o6t5HoF2KrorlN3e6FLaVF5vLHHd5+TmeGGK47eH9uyy/OMr2buL5Y3V9bSvxh2buL5Y3V9bSvxh2buL5Y3V9bSvxi1oqmdapXSoun67cKoKxmIkw6M2e1uBp8KPDYrWokFqSMtLwsEVquRVYr+L3cXKmKNoAAAAAf/9k=",
  "iVBORw0KGgoAAAANSUhEUgAAADIAAAAeCAMAAABZj73OAAAABlBMVEX///8AAABVwtN+AAAAGklEQVQ4y2NgGAWjYBSMguEFGHGCgXbZYAEAIikAG+baSDQAAAAASUVORK5CYII=",
];
const planes=["top","front","right"] as const;
const sheets:ReferenceImage[]=planes.map((plane,i)=>{
  const mimeType=i===1?"image/jpeg":"image/png";
  const w=[40,60,50][i]!, h=[20,30,30][i]!;
  return {id:plane,name:plane,mimeType,plane,dataUrl:"data:"+mimeType+";base64,"+raster[i],
    pixelWidth:w,pixelHeight:h,width:30,height:30*h/w,opacity:.6,visible:true,
    ...(i===2?{flipHorizontal:true}:{}),origin:{x:0,y:0,z:0}};
});
const first=[{u:.25,v:.75},{u:.2,v:.6},{u:.8,v:.8}];
const last=[{u:.75,v:.75},{u:.7,v:.6},{u:.3,v:.8}];

it("registers cropped XY/XZ/YZ sheets to a common datum, with locked actual Three planes after save",async()=>{
  const refs=sheets.map((s,i)=>calibrateReference(s,first[i]!,last[i]!,12,[0,0])!);
  const opened=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({referenceImages:refs}));
  if(!opened.ok) throw Error(opened.error);
  expect(opened.project.referenceImages).toEqual(refs);
  expect(opened.project.meshes).toEqual([]);
  const mock=vi.spyOn(TextureLoader.prototype,"load").mockImplementation((_url,onLoad)=>{
    const t=new Texture();queueMicrotask(()=>onLoad?.(t));return t;
  });
  const scene=new Scene(), planes=createReferencePlanes(scene);
  try {
    planes.update(opened.project.referenceImages!);await Promise.resolve();
    scene.updateMatrixWorld(true);
    const rendered=scene.getObjectByName("Locked raster references")!.children;
    expect(rendered).toHaveLength(3);
    for(const [i,mesh] of rendered.entries()){
      expect(mesh.visible).toBe(true);
      const at=({u,v}:{u:number;v:number})=>mesh.localToWorld(new Vector3(u-.5,.5-v,0));
      expect(at(first[i]!).length()).toBeLessThan(1e-10);
      expect(at(last[i]!).distanceTo(i===2?new Vector3(0,12,0):new Vector3(12,0,0))).toBeLessThan(1e-10);
      const normal=new Vector3(0,0,1).transformDirection(mesh.matrixWorld);
      const ray=new Raycaster(mesh.position.clone().add(normal),normal.negate());
      expect(ray.intersectObject(mesh)).toHaveLength(0);
    }
  } finally {planes.dispose();mock.mockRestore();}
});
it("keeps mark one by default and rejects coordinates that the file reader would drop",()=>{
  const a=first[0]!,b=last[0]!,s=sheets[0]!;
  const r=calibrateReference(s,a,b,12)!;
  expect(r.origin.x-.25*r.width).toBeCloseTo(-7.5);
  expect(r.origin.y-.25*r.height).toBeCloseTo(-3.75);
  const edge={...s,origin:{x:1e9,y:0,z:0}};
  expect(sanitizeReferenceImages([edge])).toHaveLength(1);
  expect(calibrateReference(edge,a,b,60)).toBeNull();
  expect(calibrateReference(s,a,a,12)).toBeNull();
  expect(calibrateReference(s,a,b,12,[NaN,0])).toBeNull();
});
it("moves a project-valid regional map without applying the calibration size limit", () => {
  const map = { ...sheets[0]!, width: 2e6, height: 1e6 };
  expect(sanitizeReferenceImages([map])).toHaveLength(1);
  const moved = translateReference(map, { u: .25, v: .75 }, [0, 0]);
  expect(moved).toEqual({ ...map, origin: { x: 5e5, y: 2.5e5, z: map.origin.z } });
  expect(sanitizeReferenceImages([moved])).toEqual([moved]);
  expect(calibrateReference(map, { u: 0, v: 0 }, { u: 1, v: 0 }, map.width)).toBeNull();
});
