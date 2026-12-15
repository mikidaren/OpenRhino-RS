import { expect, it } from "vitest";
import { paintMarqueeOverlay } from "./marqueeOverlay";

it("updates fractional bounds and switches Window/Crossing styles, then hides", () => {
  const node={hidden:true, style:{}, dataset:{}};
  const target=node as unknown as HTMLDivElement;
  paintMarqueeOverlay(target,{startX:10.5,startY:20,curX:38,curY:15});
  expect(node.hidden).toBe(false);
  expect(node.style).toMatchObject({left:"10.5px",top:"15px",width:"27.5px",height:"5px",
    border:"1.5px solid rgba(56, 152, 255, 0.95)"});
  expect(node.dataset).toEqual({selection:"window"});
  paintMarqueeOverlay(target,{startX:10.5,startY:20,curX:-1,curY:42});
  expect(node.style).toMatchObject({left:"-1px",top:"20px",width:"11.5px",height:"22px",
    border:"1.5px dashed rgba(64, 214, 128, 0.95)"});
  expect(node.dataset).toEqual({selection:"crossing"});
  paintMarqueeOverlay(target,null);
  expect(node.hidden).toBe(true);
});
