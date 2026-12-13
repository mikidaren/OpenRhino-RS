import { expect, it } from "vitest";
import { BufferGeometry,Float32BufferAttribute,Mesh,Vector3 } from "three";
import { objectFrame } from "./gumballFrame";
import { blockObjectAxis } from "./blockObjectAxis";

it("takes a whole block's insertion angle even at zero; leaves ordinary objects on their geometric frame",()=>{
  const blocks=[{objectIds:["a"],angleDeg:0,scale:1},{objectIds:["b"],angleDeg:90,scale:1}];
  expect(blockObjectAxis(blocks,["a"],[])).toBe(0);
  expect(blockObjectAxis(blocks,["b"],[])).toBe(90);
  expect(blockObjectAxis(blocks,["b","a"],[])).toBeUndefined();
  expect(blockObjectAxis(blocks,["b"],["c"])).toBeUndefined();
  expect(blockObjectAxis([{objectIds:["a","b"],angleDeg:90,scale:1}],["a"],[])).toBeUndefined();
  expect(blockObjectAxis(blocks,["ordinary"],[])).toBeUndefined();
  const mesh=new Mesh(new BufferGeometry().setAttribute("position",new Float32BufferAttribute([0,0,0,1,1,0,0,1,0],3)));
  const x=new Vector3(1,0,0).applyQuaternion(objectFrame(mesh));
  expect(x.x).toBeCloseTo(Math.SQRT1_2);
  expect(x.y).toBeCloseTo(Math.SQRT1_2);
});
