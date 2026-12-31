import {renderToStaticMarkup} from "react-dom/server";
import {expect,it} from "vitest";
import {DimensionSheetBlock} from "./DimensionSheetBlock";
import {validBook,page} from "./model";
import {DEFAULT_DIMENSION_STYLE,makeDimensionChain} from "../viewport/dimensionStyle";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {DraftingAnnotation} from "../viewport/drafting";
it("publishes a selected real chain at paper scale without changing measured lengths",()=>{
  const geom=makeDimensionChain([{x:0,y:0,z:0},{x:3,y:0,z:0},{x:6,y:0,z:0}],{x:0,y:-1,z:0},WORLD_TOP_CPLANE,"horizontal")!;
  const annotation:DraftingAnnotation={id:"dim",kind:"dim_chain",...geom};
  const b={x:0,y:0,w:175,h:112,text:"Dimension chain",content:"dimension" as const,dimensionId:"dim"};
  expect(validBook({project:"P",pages:[{...page(1,false,""),blocks:[b]}]})).toBe(true);
  const style={...DEFAULT_DIMENSION_STYLE,unit:"m" as const,decimals:2,showUnits:true,trailingZeros:true};
  const svg=renderToStaticMarkup(<svg><DimensionSheetBlock b={b} scale={100} annotations={[annotation]} style={style} zh={false}/></svg>);
  expect((svg.match(/3\.00 m/g)??[]).length).toBe(2);expect(svg).toContain('font-size="2.5"');
  expect(svg).toContain('x1="0" y1="0" x2="30" y2="0"');expect(svg).toContain('x1="30" y1="0" x2="60" y2="0"');
  expect(renderToStaticMarkup(<svg><DimensionSheetBlock b={b} scale={100} annotations={[]} zh={false}/></svg>)).toContain("Dimension no longer exists");
});
