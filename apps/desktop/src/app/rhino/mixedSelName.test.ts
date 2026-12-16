import {expect,it} from "vitest";
import {mixedSelName} from "./mixedSelName";
import type {ExactDocumentRegistry} from "./exactDocument";
import type {TriMeshData,CurveData} from "../../types/blueprint";
const exact={id:"body_A",name:"Roof",indices:[0,1,2]} as TriMeshData;
const peer={id:"mesh_B",name:"Peer",indices:[0,1,2]} as TriMeshData;
const owner={shellId:exact.id,archive:{version:"canonical",body:{shell:{id:exact.id}}},triangleFaceIds:["face"]} as NonNullable<ReturnType<ExactDocumentRegistry["get"]>>;
const curve={id:"profile",name:"Elevation-L"} as CurveData;
const scene={meshes:[exact,peer],curves:[curve],registry:{get:(id:string)=>id===exact.id?owner:undefined},
  layers:[{name:"Default"}],blockedMeshes:new Set<string>(),blockedCurves:new Set<string>()};
it("resolves one exact name or durable display/owner ID, and ordinary scene names",()=>{
 expect(mixedSelName(scene,"roof")).toEqual({kind:"picked",meshIds:[exact.id],curveIds:[]});
 expect(mixedSelName(scene,"body_A")).toEqual(mixedSelName(scene,"roof"));
 expect(mixedSelName(scene,"Peer")).toEqual({kind:"picked",meshIds:[peer.id],curveIds:[]});
 expect(mixedSelName(scene,"Elevation-L")).toEqual({kind:"picked",meshIds:[],curveIds:[curve.id]});
});
it("never guesses across duplicate names, hidden targets or malformed ownership",()=>{
 expect(mixedSelName({...scene,meshes:[exact,{...peer,name:"Roof"}],blockedMeshes:new Set([peer.id])},"Roof").kind).toBe("ambiguous");
 expect(mixedSelName({...scene,blockedMeshes:new Set([exact.id])},"body_A").kind).toBe("blocked");
 expect(mixedSelName({...scene,layers:[{name:"Default",layerHidden:{}}]},"Roof").kind).toBe("blocked");
 expect(mixedSelName({...scene,layers:[{name:"Default",layerLocked:{}}]},"Peer").kind).toBe("blocked");
 expect(mixedSelName({...scene,meshes:[{...exact,canonicalDisplayOwner:"other"}]},"body_A").kind).toBe("blocked");
 expect(mixedSelName({...scene,meshes:[{...exact,canonicalDisplayOwner:"body_A"}],registry:{get:()=>undefined}},"body_A").kind).toBe("blocked");
 expect(mixedSelName({...scene,meshes:[{...exact,indices:[]}]},"body_A").kind).toBe("blocked");
 expect(mixedSelName({...scene,curves:[{...curve,id:exact.id}]},"Roof").kind).toBe("blocked");
});
