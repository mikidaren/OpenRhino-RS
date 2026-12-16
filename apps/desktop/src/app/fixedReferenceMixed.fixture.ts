import { readRetainedDxfAssets } from "../cad/retainedDxfArchive";
import type { CanonicalBody } from "../api/canonicalKernel";
import { importCadFileBytes } from "../core/geometry/cadIoImport";
import { makeBox } from "../core/geometry/meshBuilders";
import { ExactDocumentRegistry } from "./rhino/exactDocument";
import { DocumentStore } from "./documentStore";

export const exactId="exact-panel";
const top=exactId+"/top";
export const canonicalFixture:CanonicalBody={
  format:"tomo.brep/1",shell:{id:exactId,topFace:top,faces:[top]},
  placement:{origin:{x:40000,y:50000,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  vertices:[],edges:[],coedges:[],loops:[],faces:[],
};
export const exactCache=()=>({...makeBox(4,.5,3,{x:40002,y:50000,z:1.5}),id:exactId,layer:"Default"});
export const canonicalOwner=()=>({
  shellId:exactId,archive:{version:"canonical" as const,body:canonicalFixture},
  volume:6,triangleFaceIds:Array(12).fill(top),
});
export const movedFirstPositions=[[108,9,19],[111,9,19],[108,11,19]];
export const secondPositions=[[201,23,27],[204,23,27],[201,25,27]];
export function parsedOrdinarySiblings() {
  const source=[
    "o SiteFaceA","v 101 13 17","v 104 13 17","v 101 15 17","f 1 2 3",
    "o SiteFaceB","v 201 23 27","v 204 23 27","v 201 25 27","f 4 5 6","",
  ].join("\n");
  return importCadFileBytes("site-faces.obj",new TextEncoder().encode(source));
}

export const fixedReference = (shift=0) => readRetainedDxfAssets([{
  id:"dxfref-grid-floor",name:"ReadOnlyFloors.dxf",reference:{
    schema:"tomo.dxf-line-reference/1",unit:"m",includeLayers:null,
    layers:[{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
    definitions:[{name:"Grid",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,4,1],closed:false}],children:[]}],
    placements:[
      {sourceOrdinal:2,definition:0,layer:0,affine:[1,0,0,1,40000+shift,50000,1,3.4]},
      {sourceOrdinal:7,definition:0,layer:0,affine:[-1,0,0,1,40020+shift,50005,1,6.8]},
    ],
  },
}]);
export const capture=()=>0;
export const untouched=()=>{};
export const twoFloorCoordinates=[[1,0,0,1,40000,50000,1,3.4],[-1,0,0,1,40020,50005,1,6.8]];
export function landExactOnFixedReference() {
  const refs=fixedReference();
  const store=new DocumentStore<number>(), ordinary=parsedOrdinarySiblings().meshes;
  if (!store.commit({sceneMeshes:ordinary,sceneCurves:[],cadLineReferences:refs},capture,untouched))
    throw Error("could not seed ordinary peers and existing certified reference");
  const previous=store.getSnapshot();
  const registry=ExactDocumentRegistry.fromMixed([canonicalOwner()]);
  if (!store.commit({sceneMeshes:[...previous.sceneMeshes,exactCache()],sceneCurves:previous.sceneCurves,
      exactRegistry:registry},capture,untouched))
    throw Error("mixed exact attach must carry pre-existing certified refs unchanged");
  return {store,refs,ordinary,registry,exactId};
}
