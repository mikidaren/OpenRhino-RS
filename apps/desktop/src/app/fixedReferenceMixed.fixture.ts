import { readRetainedDxfAssets } from "../cad/retainedDxfArchive";
import { parsedOrdinarySiblings, exactCache, canonicalOwner, exactId } from "./mixedOwnershipFixture.synthetic";
import { ExactDocumentRegistry } from "./rhino/exactDocument";
import { DocumentStore } from "./documentStore";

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

