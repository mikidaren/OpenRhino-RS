import type { ReactNode } from "react";

const point=(cx:number,cy:number)=><circle cx={cx} cy={cy} r="1.45" className="su-tool-icon__dot"/>;
const blue="su-tool-icon__fill",red="su-tool-icon__accent";

// Original workbench symbols: no traced tool graphics, logo assets, or plugin code.
const glyphs={
  select:<path d="M5 3l12 10-5 1 3 5-2 1-3-5-3 3Z" className={blue}/>,
  lasso:<><path d="M13 19c-4 1-8-2-8-7s4-8 9-8 7 3 6 6-3 5-7 5c-5 0-6 5 0 5" strokeDasharray="2 1.8"/>{point(18,5)}</>,
  paint:<><path d="M5 12l7-9 8 8-8 8Z" className={blue}/><path d="M4 12h15M8 7l-1-3"/><path d="M20 14c3 4 2 6 0 6s-3-2 0-6Z" className={red}/></>,
  eraser:<><path d="M4 14 14 4l6 6-9 9H9Z" className={blue}/><path d="m9 9 6 6M3 20h18"/></>,
  component:<><path d="m12 3 8 4v10l-8 4-8-4V7Z" className={blue}/><path d="m4 7 8 4 8-4m-8 4v10"/><path d="M3 9V6l3-2m12 16 3-2v-3" className={red}/></>,
  tag:<><path d="M3 10 11 3h7l3 3v7l-8 8Z" className={blue}/><circle cx="16" cy="8" r="1.5"/></>,
  line:<><path d="M4 19 20 5"/>{point(20,5)}{point(4,19)}</>,
  freehand:<><path d="M4 18c3 1 8-1 7-5-1-3-7-3-5-6 2-3 9-2 14 1"/>{point(20,8)}</>,
  rectangle:<><path d="M4 6h16v13H4Zm0 13L20 6"/>{point(20,6)}</>,
  rotated:<><path d="m4 16 10-12 7 6-10 12Z" className={blue}/><path d="M4 16V7m0 9h9" strokeDasharray="2 2"/>{point(14,4)}</>,
  circle:<><circle cx="12" cy="12" r="8"/><path d="M12 12l6-5"/>{point(12,12)}{point(18,7)}</>,
  polygon:<><path d="m7 5 9-1 5 7-4 8-9 1-5-7Z"/>{point(16,4)}</>,
  arcCenter:<><path d="M5 18L12 11l7 6M5 18a10 10 0 0 1 14-1"/>{point(12,11)}</>,
  arc:<><path d="M4 17h16M4 17Q12 2 20 17"/>{point(4,17)}{point(12,9)}</>,
  arcThree:<><path d="M3 16C8 3 19 4 21 14"/>{point(3,16)}{point(12,7)}{point(21,14)}</>,
  pie:<><path d="M6 19 5 6a13 13 0 0 1 14 11Z" className={blue}/>{point(6,19)}</>,
  move:<path d="M12 3v18M3 12h18m-12-6 3-3 3 3m-6 12 3 3 3-3m-9-9-3 3 3 3m12-6 3 3-3 3" className={red}/>,
  push:<><path d="m3 14 8-4 10 4-8 5-10-5Zm0 0v3l10 5 8-5v-3m-8 5v3" className={blue}/><path d="M12 14V3m-3 3 3-3 3 3" className={red}/></>,
  rotate:<path d="M4 14a8 8 0 0 1 13-9l2 2m0-4v4h-4M20 10A8 8 0 0 1 7 19l-2-2m0 4v-4h4" className={red}/>,
  sweep:<><path d="M4 19a12 12 0 0 1 16-12l-2 5m-3-6 5 1 1 4" className={red}/><path d="m3 17 6-3 4 4-6 3Z" className={blue}/></>,
  scale:<><path d="M4 10h10v10H4ZM8 16 20 4m-5 0h5v5"/>{point(14,10)}{point(20,4)}</>,
  offset:<><path d="M4 4h10v10H4Zm5 5h11v11H9Z"/><path d="m14 14 4 4" className={red}/></>,
  tape:<><rect x="4" y="5" width="11" height="10" rx="3" className={blue}/><circle cx="9" cy="10" r="2" className={red}/><path d="M12 15l7 5 2-3-6-5m2 6 2-2"/></>,
  dimension:<><path d="M4 4v15m16-15v15M4 12h16M6 10l-2 2 2 2m12-4 2 2-2 2"/>{point(4,4)}{point(20,4)}</>,
  angle:<><path d="M3 17a10 10 0 0 1 18 0ZM12 17l5-7m-5 7-5-7"/>{point(12,17)}</>,
  text:<><rect x="3" y="5" width="16" height="11" rx="1"/><path d="M7 13l2-5 2 5m-3-2h2m3-3h3m-1.5 0v5M19 16l2 4"/></>,
  axes:<><path d="M9 15V3m0 12 12-4m-12 4 3 6"/>{point(9,15)}<path d="M10 15l11-4" className={red}/></>,
  text3:<><path d="m3 19 6-15h4l6 15h-4l-1-4h-6l-1 4Zm7-8h3l-1.5-4Z"/><path d="m13 4 4 2 6 14-4-1" className={blue}/></>,
  flip:<><path d="M11 4 3 19h8Zm2 0 8 15h-8Z"/><path d="M12 3v18" className={red} strokeDasharray="2 2"/></>,
  fov:<><path d="M3 12l15-8v16Zm2 0h12"/><path d="M18 8a6 6 0 0 1 0 8" className={red}/></>,
  orbit:<><ellipse cx="12" cy="12" rx="9" ry="5"/><path d="M12 4v16"/><path d="m5 13-2-1 2-2m14 1 2 1-2 2" className={red}/></>,
  pan:<path d="M5 12v5l5 4h5l4-5V8l-2-1-1 4V5h-2v5-6h-2v6-5h-2v8l-3-3Z" className={blue}/>,
  zoom:<><circle cx="10" cy="10" r="6"/><path d="m14 14 6 6"/></>,
  zoomWindow:<><path d="M3 3h18v18H3Z" strokeDasharray="2 2"/><circle cx="10" cy="10" r="4"/><path d="m13 13 4 4"/></>,
  zoomAll:<><circle cx="12" cy="12" r="4"/><path d="M7 7 3 3m0 4V3h4m10 4 4-4m-4 0h4v4m-4 10 4 4m0-4v4h-4M7 17l-4 4m4 0H3v-4" className={red}/></>,
  previous:<><path d="M4 7h11c7 0 7 11 0 11h-3M7 4 4 7l3 3"/><rect x="8" y="12" width="8" height="7" rx="1" className={blue}/></>,
  camera:<><path d="M10 12 6 21m6-9v9m2-9 4 9M4 5h12v8H4Zm12 2 4-3v10l-4-3" className={blue}/>{point(8,8)}</>,
  walk:<><circle cx="12" cy="5" r="2"/><path d="m12 7 2 6 4 4m-4-4-5 7m1-11 3 3 4-1" className={red}/></>,
  look:<><path d="M3 12q9-13 18 0-9 13-18 0Z"/><circle cx="12" cy="12" r="3" className={blue}/></>,
  section:<><path d="M3 12h18M12 3v18m-8-9 8-5 8 5-8 5Z" className={blue}/><path d="M12 9V4m-2 2 2-2 2 2" className={red}/></>,
  shell:<><path d="M4 4h10v5h6v11H9v-6H4Z" className={blue}/><path d="M9 9h5v5" strokeDasharray="1 2"/></>,
  intersect:<><path d="M3 4h11v11H3Zm7 6h11v11H10Z" strokeDasharray="1.5 1"/><path d="M10 10h4v5h-4Z" className={blue}/></>,
  union:<><path d="M3 4h11v5h7v12H9v-7H3Z" className={blue}/><path d="M13 13h4v4h-4Z"/></>,
  subtract:<><path d="M3 4h12v12H3Z" strokeDasharray="2 1"/><path d="M15 9h6v12H9v-5h6Z" className={blue}/><path d="M4 9h6" className={red}/></>,
  trim:<><path d="M3 4h12v5H9v6H3Zm6 5h12v12H9Z"/><path d="M9 9h6v6H9Z" strokeDasharray="1 2"/></>,
  split:<><path d="M3 4h10v4H8v6H3Zm6 5h5v5H9Zm6 0h6v12H9v-6h6Z" className={blue}/></>,
  group:<><rect x="3" y="3" width="18" height="18" rx="2" strokeDasharray="2 2"/><rect x="6" y="6" width="7" height="7" className={blue}/><rect x="11" y="11" width="7" height="7" className={red}/></>,
  ungroup:<><rect x="3" y="3" width="8" height="8" className={blue}/><rect x="13" y="13" width="8" height="8" className={red}/><path d="m13 11 7-7m-4 0h4v4M11 13l-7 7m0-4v4h4"/></>,
  hide:<><path d="M3 12q9-13 18 0-9 13-18 0Z"/><circle cx="12" cy="12" r="3"/><path d="m4 20 16-16" className={red}/></>,
  show:<><path d="M3 12q9-13 18 0-9 13-18 0Z"/><circle cx="12" cy="12" r="3" className={blue}/></>,
  selectAll:<><rect x="3" y="3" width="18" height="18" rx="1" strokeDasharray="2 2"/><rect x="5" y="5" width="5" height="5" className={blue}/><rect x="14" y="5" width="5" height="5" className={blue}/><rect x="5" y="14" width="5" height="5" className={blue}/><rect x="14" y="14" width="5" height="5" className={blue}/></>,
  selectNone:<><rect x="3" y="3" width="18" height="18" rx="1" strokeDasharray="2 2"/><path d="m6 6 12 12M18 6 6 18" className={red}/></>,
  undo:<path d="M7 4 3 8l4 4M3 8h10c5 0 8 3 8 7s-3 6-7 6" className={red}/>,
  redo:<path d="m17 4 4 4-4 4m4-4H11C6 8 3 11 3 15s3 6 7 6" className={red}/>,} satisfies Record<string,ReactNode>;
export type SketchupToolGlyphName=keyof typeof glyphs;
export function SketchupToolGlyph({name}:{name:SketchupToolGlyphName}){
  return <svg className="su-tool-icon" viewBox="0 0 24 24" width="22" height="22" fill="none"
    stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round"
    aria-hidden="true" focusable="false">{glyphs[name]}</svg>;
}
