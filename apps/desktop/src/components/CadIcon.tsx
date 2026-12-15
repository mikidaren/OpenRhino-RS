import type { LucideIcon, LucideProps } from "lucide-react";
import { forwardRef, type SVGProps } from "react";

// 24-unit construction grid. Square nodes = editable points, an open
// arrowhead = action, translucent faces = solid. All marks use currentColor.
const glyphs = {
  select: <><path d="M3 8V3h5m3 0h5v3M3 11v5h3"/><path fill="currentColor" d="M9 9l12 4-5 2 4 5-1 1-5-5-2 5z"/></>,
  line: <><path d="M6 18 18 6"/><path fill="currentColor" d="M3 17h4v4H3zM17 3h4v4h-4z" stroke="none"/></>,
  polyline: <><path d="M4 19 9 9h7l4-5"/><path fill="currentColor" stroke="none" d="M2 17h4v4H2zM7 7h4v4H7zM14 7h4v4h-4zM18 2h4v4h-4z"/></>,
  rectangle: <><path d="M4 18V6h16v12z"/><path fill="currentColor" stroke="none" d="M2 16h4v4H2zM18 4h4v4h-4z"/></>,
  arc: <><path d="M4 19A15 15 0 0 1 19 4M4 4h2m-2 0v2"/><path fill="currentColor" stroke="none" d="M2 17h4v4H2zM17 2h4v4h-4z"/></>,
  box: <><path d="M3 7 12 2.5 21 7v10l-9 4.5L3 17zM3 7l9 4.5L21 7m-9 4.5v10"/><path fill="currentColor" opacity=".2" stroke="none" d="M12 11.5 21 7v10l-9 4.5z"/></>,
  plane: <path d="M2 18 8 6h14l-6 12z" fill="currentColor" fillOpacity=".16"/>,
  surfacePoints: <>
    <path d="M4 19 7 7l13-3-3 12z" fill="currentColor" fillOpacity=".12"/>
    <path d="M2 17h4v4H2zM5 5h4v4H5zM18 2h4v4h-4zM15 14h4v4h-4z" fill="currentColor" stroke="none"/>
  </>,
  surfaceGrid: <>
    <path d="M3 4q9 5 18 0v14q-9 5-18 0zM3 11q9 5 18 0M12 6.5v14"/>
    <path d="M10 11.5h4v4h-4z" fill="currentColor" stroke="none"/>
  </>,
  planarFace: <path d="M3 4h10v8h8v8H3z" fill="currentColor" fillOpacity=".35"/>,
  extrudeFace: <>
    <path d="M3 10h8v4h7v7H3z" fill="currentColor" fillOpacity=".36"/>
    <path d="m3 10 4-4h8v4h7v7l-4 4m-7-7 4-4m3 4 4-4M11 10l4-4"/>
  </>,
  pushPull: <>
    <path d="m3 17 9-4 9 4-9 4z" fill="currentColor" fillOpacity=".26"/>
    <path d="M12 2v14M8 6l4-4 4 4M8 12l4 4 4-4"/>
  </>,
  offsetCurve: <>
    <path d="M3 20V9a6 6 0 0 1 6-6h12M9 20v-8a3 3 0 0 1 3-3h9"/>
    <path d="m14 14 6 6m-5 0h5v-5"/>
  </>,
  offsetSurface: <>
    <path d="M3 17 12 13l9 4-9 4z" strokeDasharray="3 3"/>
    <path d="m3 8 9-4 9 4-9 4z" fill="currentColor" fillOpacity=".32"/>
  </>,
  insetFace: <>
    <path d="M3 3h18v18H3zM3 3l5 5m13-5-5 5m5 13-5-5M3 21l5-5"/>
    <path d="M8 8h8v8H8z" fill="currentColor" fillOpacity=".32"/>
  </>,
  cap: <>
    <path d="M4 11v6c0 5 16 5 16 0v-6M4 11c0 5 16 5 16 0"/>
    <ellipse cx="12" cy="5.5" rx="8" ry="3" fill="currentColor" fillOpacity=".42"/>
  </>,
  extrude: <><path d="M8 8 3 10.5l9 4.5 9-4.5L16 8M3 10.5V17l9 4.5 9-4.5v-6.5M12 15v6.5M12 10V2.5m-3.5 3.5L12 2.5 15.5 6"/><path fill="currentColor" opacity=".2" stroke="none" d="M12 15l9-4.5V17l-9 4.5z"/></>,
  opening: <><path fill="currentColor" fillRule="evenodd" opacity=".16" stroke="none" d="M3 5l18-2v16L3 21zM8 9l8-1v7l-8 1z"/><path d="M3 5l18-2v16L3 21zM8 9l8-1v7l-8 1z"/></>,
  layers: <path d="m2.5 7 9.5-4.5L21.5 7 12 11.5zM3 12l9 4.5 9-4.5M3 17l9 4.5 9-4.5"/>,
  moveLayer: <>
    <path d="m3 7 6-3 6 3-6 3zM3 12l6 3 2-1M3 17l6 3 6-3"/>
    <path d="M18 5v10m-3-3 3 3 3-3"/>
  </>,
  layerStates: <>
    <path d="m3 7 7-4 7 4-7 4zM3 12l7 4 2-1M3 17l7 4 2-1"/>
    <path d="M15 11h6v10l-3-2-3 2z" fill="currentColor" fillOpacity=".25"/>
  </>,
  move: <path d="M12 2.5v19M2.5 12h19M9 5.5l3-3 3 3M9 18.5l3 3 3-3M5.5 9l-3 3 3 3M18.5 9l3 3-3 3"/>,
  rotate: <><path d="M4 12a8 8 0 1 1 8 8M2 8l2 4 4-2"/><circle cx="12" cy="12" r="2" fill="currentColor" stroke="none"/></>,
  scale: <><path d="M4 12V4h7m9 9v7h-8M4 13h7v7H4zM12 12l8-8m-6 0h6v6"/><path d="M4 13h7v7H4z" fill="currentColor" opacity=".2" stroke="none"/></>,
  undo: <path d="M8 5 3 10l5 5M4 10h10a7 7 0 0 1 7 7v2"/>,
  redo: <path d="m16 5 5 5-5 5m4-5H10a7 7 0 0 0-7 7v2"/>,
  fourView: <path d="M3 3h18v18H3zM12 3v18M3 12h18"/>,
  fourViewOn: <path d="M3 3h18v7M3 3v18h7M12 3v8M3 12h8m2 5 3 3 6-7"/>,
  zoomSelected: <><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/><path fill="currentColor" stroke="none" d="M7 7h6v6H7z"/></>,
  gumball: <path d="M9 14V3m-3 3 3-3 3 3M9 14h12m-3-3 3 3-3 3M9 14l-6 6m0-4v4h4M13 8q2 0 2 2"/>,
  zoomExtents: <path d="M3 8V3h5m8 0h5v5M3 16v5h5m8 0h5v-5M7 9h10v6H7z"/>,
  importFile: <path d="M3 15v5h18v-5M12 3v12m-5-5 5 5 5-5"/>,
  exportFile: <path d="M3 15v5h18v-5M12 15V3M7 8l5-5 5 5"/>,
  clippingDrawing: <>
    <path d="M4 3h10l6 6v12H4zM14 3v6h6"/>
    <path d="m7 16 3-4 4 4 3-2"/>
  </>,
  clippingCurves: <>
    <path d="M3 4h17v12H3z" strokeDasharray="2 3"/>
    <path d="M3 15 7 8l5 7 4-3 4 3M12 15v7m-3-3 3 3 3-3"/>
  </>,
  clippingSlices: <>
    <path d="m3 7 9-5 9 5-9 5z" fill="currentColor" fillOpacity=".36"/>
    <path d="m3 11 9 5 9-5M3 16l9 5 9-5"/>
  </>,
  split: <path d="M3 6h8L7 18H3zM17 6h4v12h-8zM15 2l-1 3M10 19l-1 3"/>,
  shaded: <><circle cx="12" cy="12" r="9"/><path fill="currentColor" stroke="none" d="M12 3a9 9 0 0 1 0 18c5-5 5-13 0-18z"/></>,
  wireframe: <path d="M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 2v20M3 17l9-5 9 5"/>,
  ghosted: <><path d="M8 8h13v13H8z" fill="currentColor" fillOpacity=".22"/><path d="M3 3h12v12H3z" strokeDasharray="5 3"/></>,
  xray: <><path d="M3 8V3h5m8 0h5v5M3 16v5h5m8 0h5v-5M2 12h20"/><circle cx="12" cy="12" r="5"/></>,
  rendered: <><path d="M3 4h18v16H3zM3 17l7-8 6 7 2-2 3 3"/><circle cx="16.5" cy="8.5" r="2" fill="currentColor" stroke="none"/></>,
  arctic: <path d="M12 2v20M3 7l18 10M3 17 21 7M9 4l3 3 3-3M9 20l3-3 3 3M4 11l3-2-1-4m12 14-1-4 3-2M4 13l3 2-1 4M18 5l-1 4 3 2"/>,
  technical: <path d="M3 3v18h18zM8 14v2h2M3 9h2m-2 5h2m9 7v-2"/>,
  pen: <><path d="M3 21l4-12 8-3 3 3-3 8zM15 6l3-3 3 3-3 3M3 21l7-7"/><circle cx="11" cy="13" r="1.8" fill="currentColor" stroke="none"/></>,
  concept: <path d="M2 20h20M5 20V9l8-6v17M13 10h6v10"/>,
  artistic: <path d="M9 13 18 3a2.1 2.1 0 0 1 3 3L11 16M9 13c-6-1-3 6-7 7 5 2 10 0 9-4z"/>,
  monochrome: <><path d="M3 5h18v14H3zM9 5v14"/><path fill="currentColor" stroke="none" d="M15 5h6v14h-6z"/><path fill="currentColor" opacity=".4" stroke="none" d="M9 5h6v14H9z"/></>,
} as const;

export type CadGlyph = keyof typeof glyphs;
export type CadIconProps = Omit<SVGProps<SVGSVGElement>, "children"> & {
  glyph: CadGlyph;
  size?: 16 | 20 | 24;
};

// Buttons retain their localized title, key handlers and accessible name.
// A standalone icon may supply its own aria-label or aria-labelledby.
export const CadIcon = forwardRef<SVGSVGElement, CadIconProps>(function CadIcon(
  { glyph, size = 16, ...props }, ref,
) {
  const labelled = props["aria-label"] || props["aria-labelledby"];
  return (
    <svg xmlns="http://www.w3.org/2000/svg" ref={ref} width={size} height={size}
      viewBox="0 0 24 24" fill="none" stroke="currentColor"
      strokeWidth={size === 16 ? 2 : 1.75} strokeLinecap="round" strokeLinejoin="round"
      focusable="false" aria-hidden={labelled ? undefined : true} role={labelled ? "img" : undefined}
      {...props}>
      {glyphs[glyph]}
    </svg>
  );
});

// Preserve the existing toolbar slots (including 15px flyouts). Lucide's
// thinner stroke presets are for its own paths, not the CAD node grid.
export function cadTool(glyph: CadGlyph): LucideIcon {
  return forwardRef<SVGSVGElement, LucideProps>(function CadTool(
    { size = 16, absoluteStrokeWidth, strokeWidth, children, ...props }, ref,
  ) {
    return <CadIcon glyph={glyph} size={Number(size) <= 16 ? 16 : 24}
      width={size} height={size} ref={ref} {...props} />;
  });
}
