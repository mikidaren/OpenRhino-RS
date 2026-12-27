import * as THREE from "three";
import {it,expect} from "vitest";
import {buildSceneMesh} from "./materials";
import {makeBox} from "../core/geometry/meshBuilders";
import {buildSubObjectHighlight} from "./subObject";
import {DEFAULT_RHINO_OPTIONS,extractCoplanarFaceRegion} from "../rhino/arch";
import type {Pt} from "../app/types";

it("does not collapse a 125 mm transient and its picked highlight near easting 1e8",()=>{
 const anchor:Pt=[100000000.125,-40000000.375,1000000.25];
 const mesh=makeBox(.125,.125,.125,{x:0,y:0,z:.0625});
 const theta=37*Math.PI/180,c=Math.cos(theta),s=Math.sin(theta);
 const move=([x,y,z]:Pt):Pt=>[anchor[0]+c*x-s*y,anchor[1]+s*x+c*y,anchor[2]+z];
 mesh.positions=mesh.positions.map(move);mesh.edges=mesh.edges.map(move);
 const model=new THREE.Group();
 const record=buildSceneMesh({model,mesh,meshIndex:0,isSelected:false,isLocked:false,displayMode:"shaded",
   archProps:undefined,displayOverrides:DEFAULT_RHINO_OPTIONS.displayOverrides,exactOrigin:anchor});
 model.updateMatrixWorld(true);
 const box=new THREE.Box3().setFromObject(model);
 const ray=new THREE.Raycaster(new THREE.Vector3(anchor[0]+.01,anchor[1],anchor[2]+2),new THREE.Vector3(0,0,-1));
 const hit=ray.intersectObject(record.object,false)[0];
 expect(box.max.x-box.min.x).toBeCloseTo(.125*(c+s),6);
 expect(hit?.point.z).toBeCloseTo(anchor[2]+.125,6);
 const face=extractCoplanarFaceRegion(mesh,hit!.faceIndex!)!;
 const group=new THREE.Group();
 buildSubObjectHighlight(group,mesh,face,undefined,anchor);
 const fill=group.getObjectByName("SubObjectHighlightFill")!;
 expect(new THREE.Box3().setFromObject(fill).getSize(new THREE.Vector3()).x).toBeCloseTo(.125*(c+s),6);
 expect(group.getObjectByName("SubObjectNormalArrow")).toBeUndefined();
});
