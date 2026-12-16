import * as THREE from "three";
import { expect, it } from "vitest";
import { marqueeEdgeTest } from "./marqueeSelect";

const camera=new THREE.OrthographicCamera(-5,5,5,-5,1,20);
camera.position.set(0,0,10);
camera.updateMatrixWorld();
const pane={left:0,top:0,width:100,height:100};

it("uses entire edge path for windows and can cross an edge with both endpoints outside",()=>{
  const window=marqueeEdgeTest({startX:30,curX:70,startY:30,curY:70},camera,pane);
  const crossing=marqueeEdgeTest({startX:70,curX:30,startY:30,curY:70},camera,pane);
  expect(window([[-1,0,0],[1,0,0]])).toBe(true);
  expect(window([[-4,0,0],[4,0,0]])).toBe(false);
  expect(window([[-1,0,0],[0,3,0],[1,0,0]])).toBe(false);
  expect(crossing([[-4,0,0],[4,0,0]])).toBe(true);
  expect(crossing([[-4,4,0],[4,4,0]])).toBe(false);
});

it("rejects malformed, behind-camera and out-of-origin-pane edges",()=>{
  const crossing=marqueeEdgeTest({startX:160,curX:70,startY:30,curY:70},camera,pane);
  expect(crossing([[3,0,0],[4,0,0]])).toBe(true);
  expect(crossing([[6,0,0],[7,0,0]])).toBe(false);
  expect(crossing([[3,0,15],[4,0,15]])).toBe(false);
  expect(crossing([[3,0,0],[Infinity,0,0]])).toBe(false);
  expect(crossing([[3,0,0]])).toBe(false);
});
