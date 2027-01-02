import {expect,it} from "vitest";
import {overviewPanDecision,type OverviewPanCoverage} from "./overviewPanCoverage";
import {isNodeInViewport,isWireInViewport,visibleWorldRect} from "./blueprintReadability";
const size={width:450,height:300},zoom=0.01,pan={x:30,y:40},overscan=360;
const coverage:OverviewPanCoverage={size,zoom,rect:visibleWorldRect(pan,zoom,size,overscan)!};
const moved=(x:number,y=0)=>({x:pan.x+x,y:pan.y+y});

it("defers only while the new viewport and an early guard remain covered",()=>{
  expect(overviewPanDecision(coverage,moved(50,-100),zoom,overscan)).toBe("defer");
  expect(overviewPanDecision(coverage,moved(179,-179),zoom,overscan)).toBe("defer");
  expect(overviewPanDecision(coverage,moved(181),zoom,overscan)).toBe("schedule");
  expect(overviewPanDecision(coverage,moved(-350,300),zoom,overscan)).toBe("schedule");
  expect(overviewPanDecision(coverage,moved(361),zoom,overscan)).toBe("flush");
  expect(overviewPanDecision(coverage,moved(0,-361),zoom,overscan)).toBe("flush");
});
it("keeps zoom, unknown coverage and degenerate viewport on the ordinary path",()=>{
  expect(overviewPanDecision(coverage,moved(10),zoom*2,overscan)).toBe("schedule");
  expect(overviewPanDecision(undefined,moved(10),zoom,overscan)).toBe("schedule");
  expect(overviewPanDecision({...coverage,size:{width:0,height:300}},moved(10),zoom,overscan)).toBe("schedule");
  expect(overviewPanDecision(coverage,moved(NaN),zoom,overscan)).toBe("schedule");
});
it("every deferred visible node and crossing wire was already materialized by the previous overscan",()=>{
  const nodes=Array.from({length:10000},(_,i)=>({position:[(i%100)*1000-40000,Math.floor(i/100)*1000-40000] as [number,number]}));
  const wires=nodes.map((n,i)=>({a:{x:n.position[0],y:n.position[1]},b:{x:n.position[0]+50000+(i%3)*500,y:n.position[1]+2000}}));
  const baselineNodes=new Set(nodes.map((n,i)=>isNodeInViewport(n,180,coverage.rect,248)?i:-1));
  const baselineWires=new Set(wires.map((w,i)=>isWireInViewport(w.a,w.b,coverage.rect)?i:-1));
  for(const dx of [-180,-120,-60,0,60,120,180])for(const dy of [-180,-90,0,90,180]){
    const p=moved(dx,dy);if(overviewPanDecision(coverage,p,zoom,overscan)!=="defer")continue;
    const visible=visibleWorldRect(p,zoom,size)!;
    nodes.forEach((n,i)=>{if(isNodeInViewport(n,180,visible,248))expect(baselineNodes.has(i)).toBe(true);});
    wires.forEach((w,i)=>{if(isWireInViewport(w.a,w.b,visible))expect(baselineWires.has(i)).toBe(true);});
  }
});
