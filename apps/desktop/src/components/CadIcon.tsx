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
  extrude: <><path d="M8 8 3 10.5l9 4.5 9-4.5L16 8M3 10.5V17l9 4.5 9-4.5v-6.5M12 15v6.5M12 10V2.5m-3.5 3.5L12 2.5 15.5 6"/><path fill="currentColor" opacity=".2" stroke="none" d="M12 15l9-4.5V17l-9 4.5z"/></>,
  opening: <><path fill="currentColor" fillRule="evenodd" opacity=".16" stroke="none" d="M3 5l18-2v16L3 21zM8 9l8-1v7l-8 1z"/><path d="M3 5l18-2v16L3 21zM8 9l8-1v7l-8 1z"/></>,
  layers: <path d="m2.5 7 9.5-4.5L21.5 7 12 11.5zM3 12l9 4.5 9-4.5M3 17l9 4.5 9-4.5"/>,
  move: <path d="M12 2.5v19M2.5 12h19M9 5.5l3-3 3 3M9 18.5l3 3 3-3M5.5 9l-3 3 3 3M18.5 9l3 3-3 3"/>,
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
