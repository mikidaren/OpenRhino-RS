import {expect,it} from "vitest";
import {Vector3,Scene,Texture,TextureLoader} from "three";
import {vi} from "vitest";
import {placeDwgFloorRaster,sourcePixel,sourceRasterMapping,type XY} from "./floorReferenceBinding";
import type {ReferenceImage} from "./referenceImage";
import {captureMetadata,decodeKernelSessionProjectV2,KERNEL_SESSION_PROJECT_VERSION_V2} from "../app/kernelSessionProjectHostV2";
import {createReferencePlanes,referenceBox} from "../viewport/referencePlanes";

// Genuine small PNG from the existing raster codec test; mapping has nonzero pixel padding.
const image:ReferenceImage={id:"floor",name:"generic plan",dataUrl:"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAADCAIAAAA2iEnWAAAAFElEQVR4nGMU1MthYGBgYmBgQFAADKoAsb9Ufu8AAAAASUVORK5CYII=",mimeType:"image/png",pixelWidth:2,pixelHeight:3,plane:"top",width:1,height:1,opacity:1,visible:true,origin:{x:0,y:0,z:0}};
const mapping=sourceRasterMapping({pixels_per_source_unit:.01,pixel_offset_xy:[.25,.5],source_origin_xy:[1000,2000],y_direction:"negative"})!;
const a=sourcePixel(mapping,[.25,.5]),b=sourcePixel(mapping,[1.75,.5]);
const placement=(level:string,z:number)=>placeDwgFloorRaster(image,mapping,{sourceSha256:"a".repeat(64),pngSha256:"b".repeat(64),rasterSha256:"b".repeat(64),sheetId:"generic-plan",level,elevationM:z,sourceUnits:"Unitless",nominalUnit:"mm",sourceRegionXY:[900,1800,1200,2100],sourceAnchors:[a,b],worldAnchorsM:[[4,6],[4,6.15]]})!;

it("maps both actual raster marks including padding, rotates into the specified floor and stays non-model",async()=>{
 const ref=placement("L2",3);
 expect(ref.rotationRad).toBeCloseTo(Math.PI/2);expect(ref.origin.z).toBe(3);expect(ref.dwgFloorBinding?.metresPerSourceUnit).toBeCloseTo(.001);
 const mock=vi.spyOn(TextureLoader.prototype,"load").mockImplementation((_url,onLoad)=>{const t=new Texture();queueMicrotask(()=>onLoad?.(t));return t;});
 const scene=new Scene(),planes=createReferencePlanes(scene);
 try{planes.update([ref,...Array.from({length:13},(_,i)=>({...placement("hidden-"+i,i),id:"hidden-"+i,visible:false}))]);await Promise.resolve();scene.updateMatrixWorld(true);
 expect(scene.getObjectByName("Locked raster references")!.children).toHaveLength(1);expect(mock).toHaveBeenCalledOnce();
 const mesh=scene.getObjectByName("Locked raster references")!.children[0];
 const world=(p:XY)=>mesh.localToWorld(new Vector3(p[0]/2-.5,.5-p[1]/3,0));
 expect(world([.25,.5]).distanceTo(new Vector3(4,6,3))).toBeLessThan(1e-10);
 expect(world([1.75,.5]).distanceTo(new Vector3(4,6.15,3))).toBeLessThan(1e-10);
 expect(referenceBox(ref).getSize(new Vector3()).x).toBeCloseTo(ref.height);
 }finally{planes.dispose();mock.mockRestore();}
});
it("cold-decodes 14 actual raster underlay placements and provenance inside a native project envelope",()=>{
 const refs=Array.from({length:14},(_,i)=>({...placement("L"+i,i*3),id:"floor-"+i,visible:i===13}));
 const projectMetadata=captureMetadata({name:"Floors",referenceImages:refs});
 const decoded=decodeKernelSessionProjectV2(JSON.stringify({app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION_V2,kernelRevision:1,kernelCheckpoint:"opaque native checkpoint",projectMetadata}));
 expect(decoded.kind).toBe("session");
 if(decoded.kind==="session"){expect(decoded.archive.projectMetadata.referenceImages).toEqual(refs);expect(decoded.archive.projectMetadata.meshes).toEqual([]);}
});
