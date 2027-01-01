import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { buildSceneLightsGroup,createSceneLight } from "./lights";
describe("native viewport scene emitters",()=>{
  it("uses true area sizes, center and authored axes in LTC emitters and gizmos",()=>{
    const light=createSceneLight("RectangularLight",{id:"rect",position:[2,3,4],target:[2,3,3],up:[0,1,0],width:4,height:3});
    const root=buildSceneLightsGroup([light]);
    const holder=root.children[0]!;
    const emitter=holder.children.find(v=>v instanceof THREE.RectAreaLight) as THREE.RectAreaLight;
    expect(emitter.width).toBe(4);expect(emitter.height).toBe(3);
    expect(emitter.position.toArray()).toEqual([2,3,4]);
    const panel=holder.getObjectByName("rectangular_panel") as THREE.Mesh;
    expect((panel.geometry as THREE.PlaneGeometry).parameters).toMatchObject({width:4,height:3});
    expect(new THREE.Vector3(0,0,-1).applyQuaternion(emitter.quaternion).distanceTo(new THREE.Vector3(0,0,-1))).toBeLessThan(1e-10);
  });
  it("honors hidden vs disabled vs locked, independent of CAD geometry",()=>{
    const light=createSceneLight("PointLight",{id:"point"});
    expect(buildSceneLightsGroup([{...light,hidden:true}]).children).toHaveLength(0);
    const disabled=buildSceneLightsGroup([{...light,enabled:false,locked:true}]);
    let emitter:THREE.PointLight|undefined;
    disabled.traverse(o=>{if(o instanceof THREE.PointLight)emitter=o;if(o.userData.lightId)expect(o.userData.lightPickable).toBe(false);});
    expect(emitter?.visible).toBe(false);
    expect(disabled.getObjectByName("point_sphere")?.visible).toBe(true);
  });
  it("spot cone extends from the source toward target rather than opposite",()=>{
    const light=createSceneLight("Spotlight",{id:"spot",position:[0,0,10],target:[0,0,0],distance:0,angleDeg:30});
    const group=buildSceneLightsGroup([light]);group.updateWorldMatrix(true,true);
    const cone=group.getObjectByName("spotlight_cone") as THREE.Mesh;
    const bounds=new THREE.Box3().setFromObject(cone,true);
    expect(bounds.max.z).toBeCloseTo(10,5);expect(bounds.min.z).toBeCloseTo(0,5);
  });
});
