import { expect, it } from "vitest";
import { buildSheetSvg, buildSheetDxf, buildSheetDetailSvg, type LayoutSheet } from "./drafting";
import type { CurveData } from "../types/blueprint";

const sheet=(scale:number,view:"top"|"perspective"="top"):LayoutSheet=>({
  paperSize:"A1",project:"QA",drawingNo:"1",scale:"1:100",date:"",
  details:[{id:"d",name:"Test",view,scale}],
});
const line=(length:number):CurveData=>({kind:"Line",closed:false,points:[{x:0,y:0,z:0},{x:length,y:0,z:0}]});
function length(svg:string) {
  const path=svg.match(/<path d="M([\d.]+) ([\d.]+) L([\d.]+) ([\d.]+)/);
  expect(path).not.toBeNull();
  return Math.hypot(Number(path![1])-Number(path![3]), Number(path![2])-Number(path![4]));
}
it("prints a two-metre edge at 40 or 20 millimetres on physical A1",()=>{
  const a=buildSheetSvg(sheet(50),[],[line(2)]);
  const b=buildSheetSvg(sheet(100),[],[line(2)]);
  expect(a).toContain('width="841mm"');
  expect(length(a)).toBeCloseTo(40);
  expect(length(b)).toBeCloseTo(20);
  expect(a).toContain("1:50");
  expect(length(buildSheetDetailSvg(sheet(50),0,[],[line(2)]))).toBeCloseTo(40);
  for (const [ratio,mm] of [[50,40],[100,20]]) {
    const dxf=buildSheetDxf(sheet(ratio),[],[line(2)]);
    expect(dxf).toContain(`1:${ratio}`);
    const last=dxf.slice(dxf.lastIndexOf("\nLINE\n")).split("\n");
    expect(Math.abs(Number(last[last.indexOf("11")+1])-Number(last[last.indexOf("10")+1]))).toBeCloseTo(mm);
  }
});
it("never applies a numerical scale label to oversize or perspective fits",()=>{
  const oversized=buildSheetSvg(sheet(50),[],[line(50)]);
  const perspective=buildSheetSvg(sheet(50,"perspective"),[],[line(2)]);
  expect(oversized).toContain("Fit: not to scale (oversize)");
  expect(perspective).toContain("Fit: not to scale (perspective)");
  expect(oversized).not.toContain("1:50");
  expect(perspective).not.toContain("1:50");
});
