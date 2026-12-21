import type { LeftToolbarItem } from "../rhino/leftToolbarCatalogTypes";
import { leftToolbarGlyphGeometry } from "../rhino/leftToolbarGlyphRecipes";

const colors={model:"#9fcaf0",guide:"#8296ad",pick:"#ffd05a",change:"#8bd9ad",cut:"#ff8b85"} as const;

/** Decorative CAD diagrams. The owning button keeps the localized name,
 * planned styling and dispatch identity. Do not derive either from the glyph. */
export function RhinoLeftToolGlyph({group,item}:{
  group:string;
  item?:Pick<LeftToolbarItem,"row"|"col">;
}) {
  return <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16"
    aria-hidden="true" focusable="false" data-rhino-tool-glyph>
    {leftToolbarGlyphGeometry(group,item).map(({d,tone,dash,fill},i)=>
      <path key={i} d={d} stroke={colors[tone]} strokeWidth={fill ? .5 : 1.55}
        strokeLinecap="round" strokeLinejoin="round" strokeDasharray={dash ? "2.1 1.8" : undefined}
        fill={fill ? colors[tone] :"none"}/>)}
  </svg>;
}
