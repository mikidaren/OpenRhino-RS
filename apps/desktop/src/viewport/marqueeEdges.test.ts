import * as THREE from "three";
import { expect, it } from "vitest";
import { marqueeEdgeTest,clampMarqueeToPane,marqueeRectFromState } from "./marqueeSelect";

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

it("retains crossing versus window direction even if clamped at an exact seam",()=>{
  const pane={left:50,top:20,width:100,height:100};
  const crossing=clampMarqueeToPane({startX:50,startY:45,curX:20,curY:200},pane);
  expect(crossing).toEqual({startX:50,startY:45,curX:50,curY:120,windowSelect:false});
  expect(marqueeRectFromState(crossing).windowSelect).toBe(false);
  const window=clampMarqueeToPane({startX:100,startY:45,curX:210,curY:-10},pane);
  expect(window).toEqual({startX:100,startY:45,curX:150,curY:20});
  expect(marqueeRectFromState(window).windowSelect).toBe(true);
});
