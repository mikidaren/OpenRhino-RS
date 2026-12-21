import { expect,it } from "vitest";
import { leftToolbarCatalogPartA } from "./leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "./leftToolbarCatalogPartB";
import { leftToolbarGlyphGeometry,leftToolbarGlyphRecipe } from "./leftToolbarGlyphRecipes";

const groups=[...leftToolbarCatalogPartA,...leftToolbarCatalogPartB];
const shape=(group:string,item:{row:number;col:number})=>leftToolbarGlyphGeometry(group,item).map(piece=>piece.d).join("|");

it("gives every catalog position an explicit geometric diagram, distinct inside its own flyout",()=>{
  expect(groups).toHaveLength(14);
  expect(groups.reduce((count,group)=>count+group.items.length,0)).toBe(268);
  for(const group of groups){
    const drawings=group.items.map(item=>{
      expect(leftToolbarGlyphRecipe(group.id,item),item.id).toBeDefined();
      const glyph=leftToolbarGlyphGeometry(group.id,item);
      expect(glyph.length,item.id).toBeGreaterThan(0);
      expect(glyph.every(piece=>piece.d.startsWith("M")),item.id).toBe(true);
      return shape(group.id,item);
    });
    expect(new Set(drawings).size,group.id).toBe(group.items.length);
  }
});

it("models real Circle inputs using construction picks, guides, and distinct vertical outlines",()=>{
  const circle=groups.find(group=>group.id==="circle")!;
  const items=circle.items.map(item=>leftToolbarGlyphGeometry(circle.id,item));
  expect(items).toHaveLength(10);
  expect(items[0].some(piece=>piece.tone==="guide")).toBe(true);
  const diameter=items[1].filter(piece=>piece.tone==="pick");
  expect(diameter.some(piece=>!piece.fill && piece.d==="M4 12h16")).toBe(true);
  expect(items[2].filter(piece=>piece.fill).flatMap(piece=>piece.d.match(/M/g)??[])).toHaveLength(3);
  expect(items[6][0].d).not.toBe(items[0][0].d);
  expect(items[6][0].d).toBe(items[7][0].d);
  expect(items[7].some(piece=>piece.tone==="pick"&&!piece.fill)).toBe(true);
  expect(items[8].some(piece=>piece.dash)).toBe(true);
  expect(items[9].filter(piece=>piece.fill).flatMap(piece=>piece.d.match(/M/g)??[])).toHaveLength(7);
});

it("keeps equivalent source geometry recognizable across families and overlays the appropriate controls",()=>{
  const plane=groups.find(group=>group.id==="surface-creation")!;
  expect(shape(plane.id,{row:2,col:1})).not.toBe(shape(plane.id,{row:2,col:2}));
  expect(shape(plane.id,{row:2,col:1})).not.toBe(shape(plane.id,{row:2,col:3}));
  const cylinder=leftToolbarGlyphGeometry("solid-creation",{row:1,col:2});
  const subdCylinder=leftToolbarGlyphGeometry("subd-creation",{row:2,col:2});
  expect(subdCylinder[0].d).toBe(cylinder[0].d);
  expect(subdCylinder.slice(1).some(piece=>piece.dash)).toBe(true);
});
