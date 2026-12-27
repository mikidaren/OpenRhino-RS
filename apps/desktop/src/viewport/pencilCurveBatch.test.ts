import {expect,it} from "vitest";
import * as THREE from "three";
import {PencilCurveBatch} from "./pencilCurveBatch";

it("draws separate strips once, restores pick wires and retires changed buffers",()=>{
  const scene=new THREE.Group(), material=new THREE.LineBasicMaterial();
  const batch=new PencilCurveBatch(scene,material);
  const rows=[0,1].map(y=>{
    const origin={x:1e7,y,z:0};
    const placement={origin,x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    const positions=[[0,0,0],[2,1,0],[4,0,0]] as const;
    const cache={entityId:String(y),representation:"nurbs_polyline" as const,placement,positions};
    const wire=new THREE.Line(new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute(positions.flat(),3)),material);
    wire.position.copy(origin);scene.add(wire);
    return {cache,wire};
  });
  batch.sync(rows);
  const visible=()=>scene.children.filter(x=>x.visible);
  batch.draw(()=>{
    expect(visible()).toHaveLength(1);
    const packed=visible()[0] as THREE.LineSegments;
    expect(packed.position.x).toBe(1e7);
    expect([...packed.geometry.index!.array]).toEqual([0,1,1,2,3,4,4,5]);
    expect(packed.geometry.getAttribute("position").getY(4)).toBe(2);
  });
  const wires=rows.map(r=>r.wire);
  expect(visible()).toEqual(wires);
  rows[0].wire.material=new THREE.LineBasicMaterial();
  batch.draw(()=>expect(visible()).toEqual(wires));
  rows[0].wire.material=material;
  batch.sync(rows.slice(1));
  expect(scene.children).toEqual(wires);
});
