import {expect,it} from "vitest";
import {BlueprintViewportIndex} from "./blueprintViewportIndex";
import {isNodeInViewport,isWireInViewport,nodeWorldRect,wireWorldRect,type Point2D,type WorldRect} from "./blueprintReadability";

type DisplayNode={id:string;position:[number,number];height:number};
type DisplayWire={id:string;a:Point2D;b:Point2D};
const nodeRect=(n:DisplayNode)=>Number.isFinite(n.height)&&n.height>0?nodeWorldRect(n,n.height,248):undefined;
const wireRect=(w:DisplayWire)=>wireWorldRect(w.a,w.b);
const exactNodes=(nodes:readonly DisplayNode[],view:WorldRect|null,forced:ReadonlySet<string>)=>
  nodes.filter(n=>forced.has(n.id)||isNodeInViewport(n,n.height,view,248));
const exactWires=(wires:readonly DisplayWire[],view:WorldRect|null,forced:ReadonlySet<string>)=>
  wires.filter(w=>forced.has(w.id)||isWireInViewport(w.a,w.b,view));

it("keeps exactly the ordered visible/forced node and cubic wire sets on 10k canonical placements",()=>{
  const nodes:DisplayNode[]=Array.from({length:10000},(_,i)=>({id:`n${i}`,position:[(i%100)*360,Math.floor(i/100)*260],height:130+i%80}));
  const wires:DisplayWire[]=nodes.flatMap((n,i)=>i%100?[{id:`w${i}`,a:{x:nodes[i-1].position[0]+248,y:n.position[1]+95},b:{x:n.position[0],y:n.position[1]+60}}]:[]);
  const before=JSON.stringify([nodes,wires]),ni=new BlueprintViewportIndex(nodes,nodeRect),wi=new BlueprintViewportIndex(wires,wireRect);
  let seed=12;const random=()=>((seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296);
  for(let i=0;i<180;i++){
    const view={x:random()*36000-100,y:random()*26000-100,width:1000+random()*2500,height:700+random()*1500};
    const fn=new Set(["n9900","n1"]),fw=new Set(["w9001"]);
    const nc=ni.candidates(view,fn),wc=wi.candidates(view,fw);
    expect(nc.length).toBeLessThan(180);expect(wc.length).toBeLessThan(180);
    expect(exactNodes(nc,view,fn)).toEqual(exactNodes(nodes,view,fn));
    expect(exactWires(wc,view,fw)).toEqual(exactWires(wires,view,fw));
  }
  expect(JSON.stringify([nodes,wires])).toBe(before);
});
it("handles invalid heights/positions, duplicate forced IDs, unknown views, edge-touching and full overview without dropping entries",()=>{
  const rows:DisplayNode[]=[{id:"same",position:[500,500],height:100},{id:"same",position:[900,900],height:100},
    {id:"missingHeight",position:[9999,9999],height:NaN},{id:"badPosition",position:[NaN,0],height:140},
    {id:"edge",position:[100,10],height:10},{id:"outside",position:[100.01,10],height:10}];
  const index=new BlueprintViewportIndex(rows,nodeRect),view={x:0,y:0,width:100,height:100},forced=new Set(["same"]);
  expect(exactNodes(index.candidates(view,forced),view,forced)).toEqual(exactNodes(rows,view,forced));
  expect(index.candidates(null)).toBe(rows);expect(index.candidates({x:NaN,y:0,width:100,height:100})).toBe(rows);
  expect(index.candidates({x:-10000,y:-10000,width:30000,height:30000})).toBe(rows);
});
it("retains a true crossing wire whose endpoints lie offscreen, overshoot, hover, and current immutable projection after edit",()=>{
  const wires:DisplayWire[]=[{id:"cross",a:{x:-1000,y:30},b:{x:1000,y:30}},{id:"overshoot",a:{x:0,y:0},b:{x:10,y:0}},
    {id:"hover",a:{x:10000,y:10000},b:{x:10100,y:10000}}, {id:"bad",a:{x:NaN,y:0},b:{x:0,y:0}},
    ...Array.from({length:100},(_,i)=>({id:`outside${i}`,a:{x:5000+i*100,y:5000},b:{x:5100+i*100,y:5000}}))];
  const index=new BlueprintViewportIndex(wires,wireRect),view={x:40,y:-10,width:10,height:60},forced=new Set(["hover"]);
  expect(exactWires(index.candidates(view,forced),view,forced)).toEqual(exactWires(wires,view,forced));
  expect(exactWires(index.candidates(view,forced),view,forced).map(w=>w.id)).toEqual(["cross","overshoot","hover","bad"]);
  const next=wires.map(w=>w.id==="cross"?{...w,a:{x:-1000,y:-1000},b:{x:1000,y:-1000}}:w);
  expect(exactWires(new BlueprintViewportIndex(next,wireRect).candidates(view,forced),view,forced)).toEqual(exactWires(next,view,forced));
  expect(exactWires(index.candidates(view,forced),view,forced)[0].id).toBe("cross");
});
