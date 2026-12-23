import {expect,it} from "vitest";
import {transformCPlaneForPaneV2} from "./useExactPointToolsV2";
import {prepareExactExplicitTransformV2,sameExactTransformFrameV2} from "./exactTransformGestureV2";
import {WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import {commandDrawingFrame} from "../viewport/osnap";
import {startInteractiveSession} from "../rhino/interactive";
const owner={},base={documentId:"doc",owner,revision:2,viewportGeneration:1,baseCPlane:WORLD_TOP_CPLANE};
const frame={...base,cplane:WORLD_FRONT_CPLANE};

it("uses each actual active default view plane while retaining explicit custom construction planes",()=>{
  expect(transformCPlaneForPaneV2(WORLD_TOP_CPLANE,"front")).toBe(WORLD_FRONT_CPLANE);
  expect(transformCPlaneForPaneV2(WORLD_TOP_CPLANE,"right")).toBe(WORLD_RIGHT_CPLANE);
  expect(transformCPlaneForPaneV2(WORLD_TOP_CPLANE,"back")).toBe(WORLD_FRONT_CPLANE);
  expect(transformCPlaneForPaneV2(WORLD_TOP_CPLANE,"left")).toBe(WORLD_RIGHT_CPLANE);
  expect(transformCPlaneForPaneV2(WORLD_TOP_CPLANE,"top")).toBe(WORLD_TOP_CPLANE);
  const custom={...WORLD_FRONT_CPLANE,origin:[4,7,8] as [number,number,number]};
  expect(transformCPlaneForPaneV2(custom,"right")).toBe(custom);
  const tinyOrigin={...WORLD_TOP_CPLANE,origin:[1e-8,0,0] as [number,number,number]};
  const named={...WORLD_TOP_CPLANE,name:"User XY"};
  expect(transformCPlaneForPaneV2(tinyOrigin,"front")).toBe(tinyOrigin);
  expect(transformCPlaneForPaneV2(named,"front")).toBe(named);
  expect(prepareExactExplicitTransformV2("Rotate","90","m",frame,[0,0,0])).toMatchObject({
    transform:{kind:"rotate",world_axis:{x:0,y:-1,z:0},quarter_turns:1}
  });
});
it("continues object postselection across panes but not across a document or base CPlane replacement",()=>{
  const right={...frame,cplane:WORLD_RIGHT_CPLANE};
  expect(sameExactTransformFrameV2(frame,right,true)).toBe(true);
  expect(sameExactTransformFrameV2(frame,right)).toBe(false);
  expect(sameExactTransformFrameV2(frame,{...right,baseCPlane:{...WORLD_TOP_CPLANE}},true)).toBe(false);
  expect(sameExactTransformFrameV2(frame,{...right,revision:3},true)).toBe(false);
});
it("freezes a transform plane yet permits picks of independent world points in other panes",()=>{
  const plane=transformCPlaneForPaneV2(WORLD_TOP_CPLANE,"right",WORLD_FRONT_CPLANE);
  expect(plane).toBe(WORLD_FRONT_CPLANE);
  const session={...startInteractiveSession("Rotate3D",{},["body"]),viewportPointFrame:{
    plane,preset:"perspective" as const,anyPane:true as const,basePlane:WORLD_TOP_CPLANE}};
  expect(commandDrawingFrame("top",session,WORLD_TOP_CPLANE)).toBe(WORLD_TOP_CPLANE);
  expect(commandDrawingFrame("front",session,WORLD_TOP_CPLANE)).toBeUndefined();
  expect(commandDrawingFrame("right",session,WORLD_TOP_CPLANE)).toBeUndefined();
});
