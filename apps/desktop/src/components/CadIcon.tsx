import type { LucideIcon, LucideProps } from "lucide-react";
import { forwardRef, type SVGProps } from "react";

// Rhino 9 24×24 multi-tone CAD icon library matching the approved v3 mockup.
// Root <svg> preserves `stroke="currentColor"`, `aria-hidden`, and `width={size}`
// for test contracts while child shapes carry authentic multi-tone CAD colors.
const glyphs = {
  // ── Core Curve & Sketch ────────────────────────────────────────────────
  select: (
    <>
      <path d="M3 8V3h5m3 0h5v3M3 11v5h3" stroke="#9ec5ff" strokeDasharray="2.5 2" />
      <path fill="#eef3fa" stroke="#1b1c20" strokeWidth="1" d="M9.5 9l11.2 4-4.8 1.9 3.6 4.8-1.4 1.1-3.8-4.7-2.2 4.6z" />
    </>
  ),
  line: (
    <>
      <path d="M6 18 18 6" stroke="#eef3fa" strokeWidth="2.1" />
      <rect x="3" y="17" width="4" height="4" rx="0.6" fill="#ffd166" stroke="none" />
      <rect x="17" y="3" width="4" height="4" rx="0.6" fill="#ffd166" stroke="none" />
    </>
  ),
  polyline: (
    <>
      <path d="M4 19 9 9h7l4-5" stroke="#eef3fa" strokeWidth="2" />
      <path fill="#ffd166" stroke="none" d="M2 17h4v4H2zM7 7h4v4H7zM14 7h4v4h-4zM18 2h4v4h-4z" />
    </>
  ),
  rectangle: (
    <>
      <path d="M4 18V6h16v12z" stroke="#eef3fa" fill="rgba(79, 168, 240, 0.14)" strokeWidth="1.9" />
      <path fill="#ffd166" stroke="none" d="M2 16h4v4H2zM18 4h4v4h-4z" />
    </>
  ),
  arc: (
    <>
      <path d="M4 19A15 15 0 0 1 19 4" stroke="#eef3fa" strokeWidth="2" />
      <path d="M4 19L4 4h15" stroke="#7d92ab" strokeDasharray="2.2 2" strokeWidth="1.2" />
      <path fill="#ffd166" stroke="none" d="M2 17h4v4H2zM17 2h4v4h-4z" />
    </>
  ),
  circleTool: (
    <>
      <circle cx="12" cy="12" r="8.2" stroke="#eef3fa" strokeWidth="1.9" />
      <line x1="12" y1="12" x2="18.2" y2="6.8" stroke="#7d92ab" strokeDasharray="2 1.8" strokeWidth="1.2" />
      <circle cx="12" cy="12" r="1.8" fill="#ffd166" stroke="none" />
      <circle cx="18.2" cy="6.8" r="1.4" fill="#ffd166" stroke="none" />
    </>
  ),
  polygonTool: (
    <>
      <polygon points="12,3.4 19.6,7.8 19.6,16.2 12,20.6 4.4,16.2 4.4,7.8" stroke="#eef3fa" fill="rgba(238, 243, 250, 0.08)" strokeWidth="1.8" />
      <circle cx="12" cy="12" r="1.7" fill="#ffd166" stroke="none" />
    </>
  ),
  interpCurve: (
    <>
      <path d="M3 18C7 18 7.5 6 12 6s5 10 9 10" stroke="#eef3fa" strokeWidth="2" />
      <circle cx="3.8" cy="18" r="1.8" fill="#ffd166" stroke="none" />
      <circle cx="12" cy="6" r="1.8" fill="#ffd166" stroke="none" />
      <circle cx="20.2" cy="16" r="1.8" fill="#ffd166" stroke="none" />
    </>
  ),

  // ── Surfaces & Solids (Rhino Cerulean) ─────────────────────────────────
  box: (
    <>
      <path d="M3 7 12 2.5 21 7v10l-9 4.5L3 17z" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1.2" />
      <path d="M3 7 12 2.5 21 7l-9 4.5z" fill="#7bc4ff" stroke="none" />
      <path d="M12 11.5 21 7v10l-9 4.5z" fill="#2d7ad4" stroke="none" />
      <path d="M3 7l9 4.5L21 7m-9 4.5v10" stroke="#193857" strokeWidth="1.3" />
    </>
  ),
  sphereSolid: (
    <>
      <circle cx="12" cy="12" r="8.6" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.2" />
      <ellipse cx="12" cy="12" rx="8.6" ry="3" stroke="#193857" strokeWidth="1.05" strokeDasharray="2.2 1.8" />
      <circle cx="9" cy="8.4" r="2.4" fill="#d8eeff" opacity="0.72" stroke="none" />
    </>
  ),
  cylinderSolid: (
    <>
      <path d="M5 6.8v10.4c0 2.2 14 2.2 14 0V6.8" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.2" />
      <ellipse cx="12" cy="6.8" rx="7" ry="2.6" fill="#7bc4ff" stroke="#d8efff" strokeWidth="1.1" />
      <path d="M5 6.8c0 2.2 14 2.2 14 0" stroke="#193857" strokeWidth="1.1" />
    </>
  ),
  coneSolid: (
    <>
      <path d="M5 17.6 12 3.2l7 14.4c0 2.4-14 2.4-14 0z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.2" />
      <path d="M5 17.6c0-1.6 14-1.6 14 0" stroke="#193857" strokeWidth="1.1" strokeDasharray="2 1.8" />
    </>
  ),
  torusSolid: (
    <>
      <ellipse cx="12" cy="12.2" rx="9.2" ry="6.2" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.2" />
      <ellipse cx="12" cy="12.2" rx="3.8" ry="2.2" fill="#1e2229" stroke="#d8efff" strokeWidth="1.2" />
    </>
  ),
  pipeSolid: (
    <>
      <path d="M4.5 16.5L15.5 5.5c3-2 6 1 4 4L8.5 20.5c-2.5 2-6-1.5-4-4z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.15" />
      <ellipse cx="6.5" cy="18.5" rx="2.6" ry="2" transform="rotate(-45 6.5 18.5)" fill="#1e2229" stroke="#d8efff" strokeWidth="1.1" />
    </>
  ),
  plane: (
    <path d="M2.5 18 8 6h13.5L16 18z" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.25" />
  ),
  surfacePoints: (
    <>
      <path d="M4 19 7 7l13-3-3 12z" fill="#4fa8f0" fillOpacity="0.86" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M2 17h4v4H2zM5 5h4v4H5zM18 2h4v4h-4zM15 14h4v4h-4z" fill="#ffe066" stroke="#162b42" strokeWidth="0.6" />
    </>
  ),
  surfaceGrid: (
    <>
      <path d="M3 4q9 5 18 0v14q-9 5-18 0z" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M3 11q9 5 18 0M12 6.5v14" stroke="#193857" strokeWidth="1.15" />
      <path d="M10 11.5h4v4h-4z" fill="#ffe066" stroke="#162b42" strokeWidth="0.6" />
    </>
  ),
  planarFace: (
    <path d="M3 4h10v8h8v8H3z" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.25" />
  ),
  extrudeFace: (
    <>
      <path d="M3 10h8v4h7v7H3z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="m3 10 4-4h8v4h7v7l-4 4m-7-7 4-4m3 4 4-4M11 10l4-4" stroke="#193857" strokeWidth="1.2" />
    </>
  ),
  pushPull: (
    <>
      <path d="m3 17 9-4 9 4-9 4z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M12 2.5v13.5M8.2 6.3 12 2.5l3.8 3.8M8.2 12.2 12 16l3.8-3.8" stroke="#74f2b0" strokeWidth="2" />
    </>
  ),
  offsetCurve: (
    <>
      <path d="M3 20V9a6 6 0 0 1 6-6h12" stroke="#eef3fa" strokeWidth="1.95" />
      <path d="M9 20v-8a3 3 0 0 1 3-3h9" stroke="#74f2b0" strokeWidth="2" />
      <path d="m14 14 6 6m-5 0h5v-5" stroke="#ffe066" strokeWidth="1.8" />
    </>
  ),
  offsetSurface: (
    <>
      <path d="M3 17 12 13l9 4-9 4z" stroke="#8ca3bd" strokeDasharray="3 2.2" strokeWidth="1.35" />
      <path d="m3 8 9-4 9 4-9 4z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M12 8.2v4.8" stroke="#74f2b0" strokeWidth="1.75" />
    </>
  ),
  insetFace: (
    <>
      <path d="M3 3h18v18H3z" stroke="#eef3fa" fill="#2b4f78" fillOpacity="0.65" strokeWidth="1.4" />
      <path d="M3 3l5 5m13-5-5 5m5 13-5-5M3 21l5-5" stroke="#8ca3bd" strokeWidth="1.2" />
      <path d="M8 8h8v8H8z" fill="#4fa8f0" fillOpacity="0.94" stroke="#74f2b0" strokeWidth="1.5" />
    </>
  ),
  cap: (
    <>
      <path d="M4 11v6c0 5 16 5 16 0v-6M4 11c0 5 16 5 16 0" fill="#4fa8f0" fillOpacity="0.86" stroke="#d6eeff" strokeWidth="1.2" />
      <ellipse cx="12" cy="5.5" rx="8" ry="3" fill="#74f2b0" fillOpacity="0.92" stroke="#144d32" strokeWidth="1.15" />
    </>
  ),
  extrude: (
    <>
      <path d="M8 8 3 10.5l9 4.5 9-4.5L16 8M3 10.5V17l9 4.5 9-4.5v-6.5M12 15v6.5" stroke="#193857" strokeWidth="1.25" />
      <path fill="#4fa8f0" fillOpacity="0.94" stroke="#d6eeff" strokeWidth="1" d="M3 10.5l9 4.5 9-4.5-9-4.5zM12 15l9-4.5V17l-9 4.5z" />
      <path fill="#2d7ad4" stroke="none" d="M3 10.5 12 15v6.5L3 17z" />
      <path d="M12 10V2.5m-3.5 3.5L12 2.5 15.5 6" stroke="#74f2b0" strokeWidth="2" />
    </>
  ),
  opening: (
    <>
      <path fill="rgba(79, 168, 240, 0.28)" fillRule="evenodd" stroke="none" d="M3 5l18-2v16L3 21zM8 9l8-1v7l-8 1z" />
      <path d="M3 5l18-2v16L3 21z" stroke="#6ec0ff" strokeWidth="1.6" />
      <path d="M8 9l8-1v7l-8 1z" stroke="#ff7b72" strokeWidth="1.8" />
    </>
  ),
  loftSrf: (
    <>
      <path d="M4 18.5C7 14 17 14 20 18.5L17.5 6.5c-2.5-3-8.5-3-11 0z" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="M6.5 6.5c2.5-3 8.5-3 11 0M5.2 12.5c3.5-2.6 10.1-2.6 13.6 0M4 18.5c3-3 13-3 16 0" stroke="#ffe066" strokeWidth="1.35" />
    </>
  ),
  revolveSrf: (
    <>
      <line x1="12" y1="2.8" x2="12" y2="21.2" stroke="#ffe066" strokeDasharray="2.2 1.8" strokeWidth="1.3" />
      <path d="M7 18.2c2-3.5 1.5-8.5-1.2-11.2h12.4c-2.7 2.7-3.2 7.7-1.2 11.2z" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="M6 12.4c1.2 2.4 10.8 2.4 12 0" stroke="#193857" strokeWidth="1.2" />
    </>
  ),
  sweepSrf: (
    <>
      <path d="M3.5 18.5C6 10 14 9 20.5 5.5" stroke="#ffe066" strokeWidth="1.65" />
      <path d="M5.5 19.5c2.5-6.5 9.5-7 15-10.5" stroke="#6ec0ff" strokeWidth="2" />
      <circle cx="4.5" cy="18.8" r="2.3" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1.1" />
    </>
  ),
  shellSolid: (
    <>
      <path d="M3.5 7.2 12 3l8.5 4.2v9.6L12 21l-8.5-4.2z" fill="#4fa8f0" fillOpacity="0.9" stroke="#d8efff" strokeWidth="1.2" />
      <path d="M7 9l5-2.5L17 9v6l-5 2.5L7 15z" fill="#1e2229" stroke="#74f2b0" strokeWidth="1.35" strokeDasharray="2 1.6" />
    </>
  ),

  // ── Booleans & Curve Editing ───────────────────────────────────────────
  booleanUnion: (
    <>
      <circle cx="9.2" cy="14" r="5.6" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1.2" />
      <circle cx="14.8" cy="10" r="5.6" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1.2" />
      <path d="M9.2 8.4a5.6 5.6 0 0 1 0 11.2" fill="#4fa8f0" stroke="none" />
    </>
  ),
  booleanDiff: (
    <>
      <rect x="3.5" y="8" width="11.5" height="11.5" rx="1.2" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1.25" />
      <rect x="9.5" y="4" width="11" height="11" rx="1.2" fill="rgba(255, 107, 107, 0.34)" stroke="#ff726b" strokeWidth="1.6" strokeDasharray="2.2 1.8" />
    </>
  ),
  booleanInter: (
    <>
      <circle cx="9" cy="12" r="5.8" stroke="#7d92ab" strokeDasharray="2.2 1.8" strokeWidth="1.2" />
      <circle cx="15" cy="12" r="5.8" stroke="#7d92ab" strokeDasharray="2.2 1.8" strokeWidth="1.2" />
      <path d="M12 6.8a5.8 5.8 0 0 1 0 10.4 5.8 5.8 0 0 1 0-10.4z" fill="rgba(110, 231, 168, 0.52)" stroke="#6ee7a8" strokeWidth="1.5" />
    </>
  ),
  filletCrv: (
    <>
      <path d="M5 19V11h8V5" stroke="#7d92ab" strokeDasharray="2 1.8" strokeWidth="1.2" />
      <path d="M5 19v-6a8 8 0 0 1 8-8h6" stroke="#6ee7a8" strokeWidth="2.1" />
      <circle cx="13" cy="13" r="1.4" fill="#ffd166" stroke="none" />
    </>
  ),
  chamferCrv: (
    <>
      <path d="M5 19V5h14" stroke="#7d92ab" strokeDasharray="2 1.8" strokeWidth="1.2" />
      <path d="M5 19v-7l7-7h7" stroke="#6ee7a8" strokeWidth="2.1" />
      <circle cx="5" cy="12" r="1.4" fill="#ffd166" stroke="none" />
      <circle cx="12" cy="5" r="1.4" fill="#ffd166" stroke="none" />
    </>
  ),
  trimTool: (
    <>
      <path d="M4 19 20 5" stroke="#eef3fa" strokeWidth="1.9" />
      <path d="M4 6l10 8" stroke="#6ec0ff" strokeWidth="1.9" />
      <path d="M14 14l6 4.8" stroke="#ff7b72" strokeDasharray="2.2 1.8" strokeWidth="1.8" />
      <circle cx="12.2" cy="12.2" r="1.7" fill="#ffd166" stroke="none" />
    </>
  ),
  joinTool: (
    <>
      <path d="M3.5 16c2.5-6 6-8 8.5-4" stroke="#eef3fa" strokeWidth="1.9" />
      <path d="M12 12c2.5 4 6 2 8.5-4" stroke="#6ee7a8" strokeWidth="1.9" />
      <circle cx="12" cy="12" r="2.2" fill="#ffd166" stroke="#1b1c20" strokeWidth="0.9" />
    </>
  ),
  explodeTool: (
    <>
      <path d="M4 17 8.5 8M15.5 8 20 17M8 18.5h8" stroke="#eef3fa" strokeWidth="1.8" />
      <circle cx="12" cy="11.5" r="2" fill="#ff7b72" stroke="none" />
      <path d="M12 3v3M12 21v-2.5" stroke="#ffd166" strokeWidth="1.5" />
    </>
  ),
  split: (
    <>
      <path d="M3 6h8L7 18H3z" fill="rgba(79, 168, 240, 0.3)" stroke="#6ec0ff" strokeWidth="1.6" />
      <path d="M17 6h4v12h-8z" fill="rgba(110, 231, 168, 0.28)" stroke="#6ee7a8" strokeWidth="1.6" />
      <path d="M15 2.5 9.8 21.5" stroke="#ffd166" strokeWidth="1.8" strokeDasharray="2.4 1.8" />
    </>
  ),

  // ── Layers (Iconic Rhino RGB Stacked) ──────────────────────────────────
  layers: (
    <>
      <polygon points="2.5,16.5 12,12 21.5,16.5 12,21" fill="#5da6e8" stroke="#b9deff" strokeWidth="0.7" />
      <polygon points="2.5,12 12,7.5 21.5,12 12,16.5" fill="#51cf66" stroke="#c3f5cf" strokeWidth="0.7" />
      <polygon points="2.5,7.5 12,3 21.5,7.5 12,12" fill="#e85d5d" stroke="#ffd0d0" strokeWidth="0.7" />
    </>
  ),
  moveLayer: (
    <>
      <polygon points="2.5,16.5 9.2,13 15.8,16.5 9.2,20" fill="#5da6e8" stroke="#b9deff" strokeWidth="0.6" />
      <polygon points="2.5,11.8 9.2,8.3 15.8,11.8 9.2,15.3" fill="#51cf66" stroke="#c3f5cf" strokeWidth="0.6" />
      <polygon points="2.5,7 9.2,3.5 15.8,7 9.2,10.5" fill="#e85d5d" stroke="#ffd0d0" strokeWidth="0.6" />
      <path d="M18.4 5v10.5m-3-3 3 3 3-3" stroke="#ffd166" strokeWidth="2" />
    </>
  ),
  layerStates: (
    <>
      <polygon points="2.5,16.2 9.4,12.8 16.4,16.2 9.4,19.6" fill="#5da6e8" stroke="#b9deff" strokeWidth="0.6" />
      <polygon points="2.5,11.6 9.4,8.2 16.4,11.6 9.4,15" fill="#51cf66" stroke="#c3f5cf" strokeWidth="0.6" />
      <polygon points="2.5,7 9.4,3.6 16.4,7 9.4,10.4" fill="#e85d5d" stroke="#ffd0d0" strokeWidth="0.6" />
      <path d="M14.8 10.8h6.4v10l-3.2-2-3.2 2z" fill="#ffd166" stroke="#fff3bf" strokeWidth="0.7" />
    </>
  ),

  // ── Transforms, SubD & Mesh ────────────────────────────────────────────
  move: (
    <path d="M12 2.5v19M2.5 12h19M9 5.5l3-3 3 3M9 18.5l3 3 3-3M5.5 9l-3 3 3 3M18.5 9l3 3-3 3" stroke="#7fc1ff" strokeWidth="1.9" />
  ),
  copyTool: (
    <>
      <rect x="4" y="8" width="11" height="11" rx="1.4" stroke="#7d92ab" strokeDasharray="2.2 1.8" strokeWidth="1.5" />
      <rect x="9" y="4" width="11" height="11" rx="1.4" fill="rgba(110, 231, 168, 0.24)" stroke="#6ee7a8" strokeWidth="1.7" />
    </>
  ),
  rotate: (
    <>
      <path d="M4.2 12a7.8 7.8 0 1 1 7.8 7.8M2 8.2l2.2 3.8 4-2" stroke="#6ee7a8" strokeWidth="1.9" />
      <circle cx="12" cy="12" r="2.1" fill="#ffd166" stroke="none" />
    </>
  ),
  scale: (
    <>
      <path d="M4 12V4h7m9 9v7h-8" stroke="#7d92ab" strokeDasharray="2 1.8" strokeWidth="1.4" />
      <path d="M4 13h7v7H4z" fill="rgba(79, 168, 240, 0.35)" stroke="#6ec0ff" strokeWidth="1.6" />
      <path d="M12 12l8-8m-6 0h6v6" stroke="#6ee7a8" strokeWidth="1.9" />
    </>
  ),
  mirrorTool: (
    <>
      <line x1="12" y1="2.8" x2="12" y2="21.2" stroke="#ffd166" strokeDasharray="2.4 1.8" strokeWidth="1.5" />
      <polygon points="3.5,17.5 9.6,6.5 9.6,17.5" fill="rgba(79, 168, 240, 0.35)" stroke="#6ec0ff" strokeWidth="1.5" />
      <polygon points="20.5,17.5 14.4,6.5 14.4,17.5" fill="rgba(110, 231, 168, 0.3)" stroke="#6ee7a8" strokeWidth="1.5" />
    </>
  ),
  arrayLinear: (
    <>
      <rect x="3" y="9" width="4.4" height="6" rx="0.7" fill="rgba(79, 168, 240, 0.35)" stroke="#6ec0ff" strokeWidth="1.4" />
      <rect x="9.8" y="9" width="4.4" height="6" rx="0.7" fill="rgba(110, 231, 168, 0.3)" stroke="#6ee7a8" strokeWidth="1.4" />
      <rect x="16.6" y="9" width="4.4" height="6" rx="0.7" fill="rgba(110, 231, 168, 0.3)" stroke="#6ee7a8" strokeWidth="1.4" />
      <path d="M4 18.8h16m-2.5-2 2.5 2-2.5 2" stroke="#ffd166" strokeWidth="1.4" />
    </>
  ),
  arrayPolar: (
    <>
      <circle cx="12" cy="12" r="7.5" stroke="#7d92ab" strokeDasharray="2 2" strokeWidth="1.2" />
      <circle cx="12" cy="4.5" r="2" fill="#6ec0ff" stroke="none" />
      <circle cx="19.5" cy="12" r="2" fill="#6ee7a8" stroke="none" />
      <circle cx="12" cy="19.5" r="2" fill="#6ee7a8" stroke="none" />
      <circle cx="4.5" cy="12" r="2" fill="#6ee7a8" stroke="none" />
      <circle cx="12" cy="12" r="1.5" fill="#ffd166" stroke="none" />
    </>
  ),
  subdBox: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="4.5" fill="#2cc7c7" fillOpacity="0.92" stroke="#c8ffff" strokeWidth="1.25" />
      <path d="M4 12h16M12 4v16" stroke="#125656" strokeWidth="1.3" />
    </>
  ),
  subdSphere: (
    <>
      <circle cx="12" cy="12" r="8.5" fill="#2cc7c7" fillOpacity="0.9" stroke="#c8ffff" strokeWidth="1.2" />
      <ellipse cx="12" cy="12" rx="8.5" ry="3.2" stroke="#125656" strokeWidth="1.15" />
      <ellipse cx="12" cy="12" rx="3.2" ry="8.5" stroke="#125656" strokeWidth="1.15" />
    </>
  ),
  subdCylinder: (
    <>
      <path d="M5.5 6.8v10.4c0 2.2 13 2.2 13 0V6.8" fill="#2cc7c7" fillOpacity="0.9" stroke="#c8ffff" strokeWidth="1.2" />
      <ellipse cx="12" cy="6.8" rx="6.5" ry="2.5" fill="#63e6e6" stroke="#c8ffff" strokeWidth="1.1" />
      <path d="M12 9.3v10.2M5.5 12c2.5 1.8 10.5 1.8 13 0" stroke="#125656" strokeWidth="1.1" />
    </>
  ),
  subdPlane: (
    <>
      <rect x="3.8" y="6.2" width="16.4" height="11.6" rx="2.6" fill="#2cc7c7" fillOpacity="0.9" stroke="#c8ffff" strokeWidth="1.2" />
      <path d="M3.8 12h16.4M9.4 6.2v11.6M14.6 6.2v11.6" stroke="#125656" strokeWidth="1.15" />
    </>
  ),
  meshGrid: (
    <>
      <polygon points="12,3.5 20.5,12 12,20.5 3.5,12" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.2" />
      <path d="M12 3.5v17M3.5 12h17M7.75 7.75l8.5 8.5M16.25 7.75l-8.5 8.5" stroke="#3c1b4a" strokeWidth="1.15" />
    </>
  ),

  // ── Navigation, History & Exchange ─────────────────────────────────────
  undo: (
    <path d="M8 5.2 3 10.2l5 5M4 10.2h10a6.8 6.8 0 0 1 6.8 6.8v1.5" stroke="#9ec5ff" strokeWidth="2.1" />
  ),
  redo: (
    <path d="m16 5.2 5 5-5 5m4-5H10a6.8 6.8 0 0 0-6.8 6.8v1.5" stroke="#9ec5ff" strokeWidth="2.1" />
  ),
  fourView: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="1.2" stroke="#eef3fa" fill="rgba(158, 197, 255, 0.1)" strokeWidth="1.6" />
      <path d="M12 3.5v17M3.5 12h17" stroke="#7fc1ff" strokeWidth="1.5" />
    </>
  ),
  fourViewOn: (
    <>
      <path d="M3 3h18v7M3 3v18h7M12 3v8M3 12h8" stroke="#7fc1ff" strokeWidth="1.7" />
      <path d="m13 17 3 3 6-7" stroke="#6ee7a8" strokeWidth="2.1" />
    </>
  ),
  zoomSelected: (
    <>
      <circle cx="10" cy="10" r="6.8" stroke="#eef3fa" fill="rgba(79, 168, 240, 0.14)" strokeWidth="1.8" />
      <path d="m15 15 6 6" stroke="#eef3fa" strokeWidth="2.1" />
      <path fill="#ffd166" stroke="none" d="M7 7h6v6H7z" />
    </>
  ),
  gumball: (
    <>
      <path d="M9 14V3.2m-2.8 2.8L9 3.2l2.8 2.8" stroke="#4fa8f0" strokeWidth="2" />
      <path d="M9 14h11.6m-2.8-2.8 2.8 2.8-2.8 2.8" stroke="#ff6b6b" strokeWidth="2" />
      <path d="M9 14l-5.6 5.6m0-3.6v3.6H7" stroke="#51cf66" strokeWidth="2" />
      <path d="M13 8.2a2.4 2.4 0 0 1 2.2 2.2" stroke="#ffd166" strokeWidth="1.6" />
    </>
  ),
  zoomExtents: (
    <>
      <path d="M3 8V3h5m8 0h5v5M3 16v5h5m8 0h5v-5" stroke="#9ec5ff" strokeWidth="1.8" />
      <rect x="7" y="9" width="10" height="6" fill="rgba(79, 168, 240, 0.3)" stroke="#6ec0ff" strokeWidth="1.5" />
    </>
  ),
  importFile: (
    <>
      <path d="M3.5 15.5v4.5h17v-4.5" stroke="#cbd3df" strokeWidth="1.8" />
      <path d="M12 3.5v11.5m-4.5-4.5L12 15l4.5-4.5" stroke="#6ec0ff" strokeWidth="2.1" />
    </>
  ),
  exportFile: (
    <>
      <path d="M3.5 15.5v4.5h17v-4.5" stroke="#cbd3df" strokeWidth="1.8" />
      <path d="M12 15V3.5M7.5 8 12 3.5 16.5 8" stroke="#6ee7a8" strokeWidth="2.1" />
    </>
  ),
  dxfImport: (
    <>
      <path d="M5 3h9l5 5v12.5a.8.8 0 0 1-.8.8H5a.8.8 0 0 1-.8-.8V3.8A.8.8 0 0 1 5 3z" fill="rgba(79, 168, 240, 0.2)" stroke="#6ec0ff" strokeWidth="1.5" />
      <path d="M14 3v5h5" stroke="#6ec0ff" strokeWidth="1.3" />
      <path d="M11.6 10.2v6.6m-2.8-2.8 2.8 2.8 2.8-2.8" stroke="#ffd166" strokeWidth="1.9" />
    </>
  ),
  dxfExport: (
    <>
      <path d="M5 3h9l5 5v12.5a.8.8 0 0 1-.8.8H5a.8.8 0 0 1-.8-.8V3.8A.8.8 0 0 1 5 3z" fill="rgba(110, 231, 168, 0.18)" stroke="#6ee7a8" strokeWidth="1.5" />
      <path d="M14 3v5h5" stroke="#6ee7a8" strokeWidth="1.3" />
      <path d="M11.6 16.8v-6.6m-2.8 2.8 2.8-2.8 2.8 2.8" stroke="#ffd166" strokeWidth="1.9" />
    </>
  ),

  // ── Clipping & Drafting ────────────────────────────────────────────────
  clippingDrawing: (
    <>
      <path d="M4 3h10l6 6v12H4zM14 3v6h6" fill="rgba(230, 237, 247, 0.12)" stroke="#cbd3df" strokeWidth="1.5" />
      <path d="m7 16 3-4 4 4 3-2" stroke="#6ec0ff" strokeWidth="1.8" />
    </>
  ),
  clippingCurves: (
    <>
      <path d="M3 4h17v12H3z" stroke="#7d92ab" strokeDasharray="2.2 2.4" strokeWidth="1.3" />
      <path d="M3 15 7 8l5 7 4-3 4 3" stroke="#6ec0ff" strokeWidth="1.8" />
      <path d="M12 15v6.5m-2.6-2.6 2.6 2.6 2.6-2.6" stroke="#ffd166" strokeWidth="1.7" />
    </>
  ),
  clippingSlices: (
    <>
      <path d="m3 7 9-4.5L21 7l-9 4.5z" fill="rgba(255, 209, 102, 0.42)" stroke="#ffd166" strokeWidth="1.5" />
      <path d="m3 12 9 4.5 9-4.5M3 16.8l9 4.5 9-4.5" stroke="#6ec0ff" strokeWidth="1.5" />
    </>
  ),
  make2dTool: (
    <>
      <path d="M3 18h18M4.5 18V7.5l6-3.5v14M10.5 10.5h7v7.5" stroke="#eef3fa" strokeWidth="1.6" />
      <path d="M13.5 13.5h2v2h-2z" fill="#7fc1ff" stroke="none" />
    </>
  ),
  measureRuler: (
    <>
      <rect x="3" y="8.5" width="18" height="7" rx="1.2" transform="rotate(-30 12 12)" fill="rgba(255, 209, 102, 0.22)" stroke="#ffd166" strokeWidth="1.6" />
      <path d="M7.5 14.5l1.5 2.5M10.5 12.7l1 1.7M13.5 10.9l1.5 2.5" stroke="#ffd166" strokeWidth="1.4" />
    </>
  ),

  // ── Standard Ribbon Bespoke Icons (v3 approved) ────────────────────────
  newDoc: (
    <>
      <path d="M5.5 3h8.5l5 5v12.5a1 1 0 0 1-1 1h-12.5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" fill="#dde4ef" stroke="#8592a6" strokeWidth="1" />
      <path d="M14 3v5h5z" fill="#aeb8c7" stroke="none" />
    </>
  ),
  openFolder: (
    <>
      <path d="M2.8 6.8a1.2 1.2 0 0 1 1.2-1.2h5.2l2 2.2h8.8a1.2 1.2 0 0 1 1.2 1.2v9a1.2 1.2 0 0 1-1.2 1.2H4a1.2 1.2 0 0 1-1.2-1.2z" fill="#d99f2e" stroke="#f7cf6c" strokeWidth="0.9" />
      <path d="M2.8 10.4h18.4v7.6a1.2 1.2 0 0 1-1.2 1.2H4a1.2 1.2 0 0 1-1.2-1.2z" fill="#f0be4a" stroke="none" />
    </>
  ),
  saveDisk: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="2" fill="#4f93e6" stroke="#8ec2ff" strokeWidth="1" />
      <rect x="7" y="3.5" width="9.5" height="5.8" rx="0.5" fill="#dce8f8" stroke="none" />
      <rect x="7" y="13.5" width="10" height="7" rx="0.6" fill="#25354a" stroke="none" />
    </>
  ),
  blueprintGh: (
    <>
      <circle cx="12" cy="12" r="9" fill="#3ba552" stroke="#7ee3a2" strokeWidth="1" />
      <path d="M7.5 9c3 0 4 6 9 6" stroke="#ffffff" strokeWidth="1.5" />
      <circle cx="7.5" cy="9" r="1.9" fill="#ffffff" stroke="none" />
      <circle cx="16.5" cy="15" r="1.9" fill="#ffd43b" stroke="none" />
    </>
  ),
  buildRun: (
    <>
      <circle cx="12" cy="12" r="8.6" fill="rgba(81, 207, 102, 0.2)" stroke="#51cf66" strokeWidth="1.7" />
      <polygon points="9.8,7.6 17.4,12 9.8,16.4" fill="#51cf66" stroke="none" />
    </>
  ),
  hideEye: (
    <>
      <path d="M2.8 12q9.2-8.2 18.4 0-9.2 8.2-18.4 0z" stroke="#e5c85c" strokeWidth="1.7" />
      <circle cx="12" cy="12" r="2.7" fill="#e5c85c" stroke="none" />
      <path d="M4.5 4.5l15 15" stroke="#ff7b72" strokeWidth="1.9" />
    </>
  ),
  showEye: (
    <>
      <path d="M2.8 12q9.2-8.2 18.4 0-9.2 8.2-18.4 0z" stroke="#ffd43b" fill="rgba(255, 212, 59, 0.16)" strokeWidth="1.7" />
      <circle cx="12" cy="12" r="2.8" fill="#ffd43b" stroke="none" />
    </>
  ),
  lockPad: (
    <>
      <path d="M7.6 11V7.6a4.4 4.4 0 0 1 8.8 0V11" stroke="#e29d4b" strokeWidth="2" />
      <rect x="5" y="10.8" width="14" height="10" rx="2" fill="#e29d4b" stroke="#ffd8a8" strokeWidth="0.8" />
    </>
  ),
  unlockPad: (
    <>
      <path d="M8.2 11V7.4a4.2 4.2 0 0 1 7.6-2.2" stroke="#9ec5ff" strokeWidth="1.9" />
      <rect x="5" y="10.8" width="14" height="10" rx="2" stroke="#9ec5ff" fill="rgba(158, 197, 255, 0.14)" strokeWidth="1.6" />
    </>
  ),
  optionsGear: (
    <>
      <circle cx="12" cy="12" r="7.2" stroke="#e5c85c" fill="rgba(229, 200, 92, 0.15)" strokeWidth="2.4" strokeDasharray="3.2 2.4" />
      <circle cx="12" cy="12" r="2.9" fill="#e5c85c" stroke="none" />
    </>
  ),
  helpBadge: (
    <>
      <circle cx="12" cy="12" r="9" fill="#3a7bd5" stroke="#69a7f5" strokeWidth="0.9" />
      <path d="M9.1 9.2a3.1 3.1 0 1 1 4.3 2.8c-.9.4-1.4 1-1.4 2" stroke="#ffffff" strokeWidth="2.2" />
      <circle cx="12" cy="17.2" r="1.25" fill="#ffffff" stroke="none" />
    </>
  ),
  shortcutsKey: (
    <>
      <rect x="3" y="5.5" width="18" height="13" rx="2.2" fill="#2c323d" stroke="#ffd166" strokeWidth="1.5" />
      <path d="M6.8 9.6h1.6M11 9.6h1.6M15.2 9.6h1.6M7.2 14h9.6" stroke="#eef3fa" strokeWidth="1.6" />
    </>
  ),
  cloudTool: (
    <>
      <path d="M6 18.5a4 4 0 1 1-.3-8A6.4 6.4 0 0 1 18 9.7a4.4 4.4 0 1 1 0 8.8Z" fill="#9ac7ee" stroke="#dcebf8" strokeWidth="1.1" />
      <path d="M5.4 15.4c3 .7 6.1.1 7.8-1.8 1.8 1.2 3.7 1.3 6.2.4" stroke="#4079ae" strokeWidth="1.5" />
    </>
  ),
  windTool: (
    <>
      <path d="M3 8h13a2.8 2.8 0 1 0-2.8-2.8M3 12h17a2.8 2.8 0 1 1-2.8 2.8" stroke="#6cbbe8" strokeWidth="1.8" />
      <path d="M5 16h6.5a2.8 2.8 0 1 1-2.8 2.8" stroke="#b8e5f4" strokeWidth="1.8" />
    </>
  ),
  sunTool: (
    <>
      <circle cx="12" cy="12" r="4.8" fill="#ff922b" stroke="#ffd43b" strokeWidth="1" />
      <path d="M12 2.6v2.6M12 18.8v2.6M2.6 12h2.6M18.8 12h2.6M5.4 5.4l1.8 1.8M16.8 16.8l1.8 1.8M18.6 5.4l-1.8 1.8M7.2 16.8l-1.8 1.8" stroke="#ffd43b" strokeWidth="1.8" />
    </>
  ),
  cameraRender: (
    <>
      <path d="M3 8.2h3.5l1.4-2.2h8.2l1.4 2.2H21a1.2 1.2 0 0 1 1.2 1.2v9a1.2 1.2 0 0 1-1.2 1.2H3a1.2 1.2 0 0 1-1.2-1.2v-9A1.2 1.2 0 0 1 3 8.2z" fill="#9aa8bc" stroke="#dce4ef" strokeWidth="1" />
      <circle cx="12" cy="13.8" r="3.8" fill="#3a7bd5" stroke="#1b1c20" strokeWidth="1.2" />
    </>
  ),
  pointsOn: (
    <>
      <path d="M3.5 18C6.5 10 11 5.5 20.5 6" stroke="#eef3fa" strokeWidth="1.7" />
      <path d="M3.5 18 8 6l12.5 0" stroke="#7d92ab" strokeDasharray="2 1.8" strokeWidth="1.1" />
      <circle cx="3.5" cy="18" r="1.9" fill="#ffd166" stroke="none" />
      <circle cx="8" cy="6" r="1.9" fill="#ffd166" stroke="none" />
      <circle cx="20.5" cy="6" r="1.9" fill="#ffd166" stroke="none" />
    </>
  ),
  pointsOff: (
    <>
      <path d="M3.5 18C6.5 10 11 5.5 20.5 6" stroke="#9aa8bc" strokeWidth="1.7" />
      <path d="M6 6l12 12" stroke="#ff7b72" strokeWidth="1.8" />
    </>
  ),
  cplaneAxis: (
    <>
      <path d="M3.5 15.8 10 11h10.5l-6.5 4.8z" fill="rgba(79, 168, 240, 0.24)" stroke="#7d92ab" strokeWidth="1.1" />
      <path d="M10 13.5V4" stroke="#4fa8f0" strokeWidth="1.9" />
      <path d="M10 13.5h8.2" stroke="#ff6b6b" strokeWidth="1.9" />
      <path d="M10 13.5l-5 4.5" stroke="#51cf66" strokeWidth="1.9" />
    </>
  ),
  deleteTrash: (
    <path d="M5.8 5.8l12.4 12.4M18.2 5.8 5.8 18.2" stroke="#ff7b72" strokeWidth="2.4" />
  ),
  groupTool: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="1.6" stroke="#ffd166" strokeDasharray="2.5 2" strokeWidth="1.3" />
      <rect x="6.6" y="7" width="5.2" height="5.2" fill="#6ec0ff" stroke="none" />
      <circle cx="14.6" cy="14.6" r="2.8" fill="#6ee7a8" stroke="none" />
    </>
  ),
  blockTool: (
    <>
      <path d="M12 3.2 20 7.2v9.6l-8 4-8-4V7.2z" fill="rgba(110, 231, 168, 0.28)" stroke="#6ee7a8" strokeWidth="1.6" />
      <path d="M4 7.2l8 4 8-4M12 11.2v9.6" stroke="#c3f5cf" strokeWidth="1.1" />
      <circle cx="12" cy="11.2" r="1.6" fill="#ffd166" stroke="none" />
    </>
  ),
  osnapMagnet: (
    <>
      <path d="M6 4v7.5a6 6 0 0 0 12 0V4" stroke="#ff7b72" strokeWidth="3.2" />
      <rect x="4.4" y="3.2" width="3.2" height="3.2" fill="#eef3fa" stroke="none" />
      <rect x="16.4" y="3.2" width="3.2" height="3.2" fill="#eef3fa" stroke="none" />
    </>
  ),

  // ── Display Mode Preview Glyphs (Rhino 9 Shaded Spheres/Modes) ─────────
  shaded: (
    <>
      <circle cx="12" cy="12" r="8.8" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1.2" />
      <path fill="#2d7ad4" stroke="none" d="M12 3.2a8.8 8.8 0 0 1 0 17.6c4.6-4.4 4.6-13.2 0-17.6z" />
      <circle cx="8.8" cy="8.5" r="2.2" fill="#e6f5ff" opacity="0.78" stroke="none" />
    </>
  ),
  wireframe: (
    <path d="M3 7l9-4.5L21 7v10l-9 4.5L3 17zM3 7l9 4.5L21 7M12 2.5v19M3 17l9-4.5 9 4.5" stroke="#9ec5ff" strokeWidth="1.45" />
  ),
  ghosted: (
    <>
      <path d="M8.5 8.5h12v12h-12z" fill="rgba(165, 216, 255, 0.25)" stroke="#7fc1ff" strokeWidth="1.4" />
      <path d="M3.5 3.5h12v12h-12z" stroke="#eef3fa" strokeDasharray="3.2 2.4" strokeWidth="1.4" />
    </>
  ),
  xray: (
    <>
      <path d="M3 8V3h5m8 0h5v5M3 16v5h5m8 0h5v-5M2 12h20" stroke="#7fc1ff" strokeWidth="1.4" />
      <circle cx="12" cy="12" r="4.8" fill="rgba(56, 217, 217, 0.28)" stroke="#38d9d9" strokeWidth="1.5" />
    </>
  ),
  rendered: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="1.6" fill="#233248" stroke="#6ec0ff" strokeWidth="1.4" />
      <path d="M3 17l7-7.5 5.5 6 2-2 3.5 3.5v3H3z" fill="#5da6e8" opacity="0.7" stroke="none" />
      <circle cx="16.5" cy="8.5" r="2.1" fill="#ffd43b" stroke="none" />
    </>
  ),
  arctic: (
    <path d="M12 2.5v19M3 7l18 10M3 17 21 7M9.2 4.5 12 7l2.8-2.5M9.2 19.5 12 17l2.8 2.5" stroke="#d8f0ff" strokeWidth="1.7" />
  ),
  technical: (
    <>
      <path d="M3 3v18h18z" fill="rgba(79, 168, 240, 0.2)" stroke="#6ec0ff" strokeWidth="1.6" />
      <path d="M8 14v2.2h2.2M3 9h2m-2 5h2m9 7v-2" stroke="#eef3fa" strokeWidth="1.4" />
    </>
  ),
  pen: (
    <>
      <path d="M3 21l4-12 8-3 3 3-3 8zM3 21l7-7" fill="rgba(255, 209, 102, 0.22)" stroke="#ffd166" strokeWidth="1.6" />
      <path d="M15 6l3-3 3 3-3 3" stroke="#eef3fa" strokeWidth="1.5" />
      <circle cx="11" cy="13" r="1.7" fill="#ffd166" stroke="none" />
    </>
  ),
  concept: (
    <>
      <path d="M2.5 20h19" stroke="#9aa8bc" strokeWidth="1.6" />
      <path d="M5 20V9l7.5-5.5V20z" fill="rgba(110, 231, 168, 0.26)" stroke="#6ee7a8" strokeWidth="1.5" />
      <path d="M12.5 10h6v10z" fill="rgba(79, 168, 240, 0.26)" stroke="#6ec0ff" strokeWidth="1.5" />
    </>
  ),
  artistic: (
    <path d="M9 13 18 3a2.1 2.1 0 0 1 3 3L11 16M9 13c-6-1-3 6-7 7 5 2 10 0 9-4z" fill="rgba(240, 101, 149, 0.24)" stroke="#f06595" strokeWidth="1.6" />
  ),
  monochrome: (
    <>
      <path d="M3 5h18v14H3z" stroke="#cbd3df" strokeWidth="1.5" />
      <path fill="#eef3fa" stroke="none" d="M15 5h6v14h-6z" />
      <path fill="#7d8999" stroke="none" d="M9 5h6v14H9z" />
    </>
  ),

  // ── Transform Tab (Complete Multi-Tone Set) ────────────────────────────
  rotate3dTool: (
    <>
      <ellipse cx="12" cy="12" rx="8.5" ry="4" stroke="#6ec0ff" strokeWidth="1.6" />
      <ellipse cx="12" cy="12" rx="4" ry="8.5" stroke="#74f2b0" strokeWidth="1.6" />
      <circle cx="12" cy="12" r="2" fill="#ffe066" stroke="none" />
    </>
  ),
  scale1dTool: (
    <>
      <rect x="3.5" y="8.5" width="5.5" height="7" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="M11.5 12h9M17.5 9l3 3-3 3" stroke="#74f2b0" strokeWidth="2" />
      <rect x="13.5" y="8.5" width="0.1" height="0.1" stroke="none" />
    </>
  ),
  scale2dTool: (
    <>
      <rect x="3.5" y="10.5" width="7" height="7" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.15" />
      <rect x="3.5" y="5" width="13" height="12.5" stroke="#74f2b0" strokeDasharray="2.2 1.8" strokeWidth="1.5" />
      <path d="M10.5 10.5l9.5-5m-3.5-.5 3.5.5-.5 3.5" stroke="#ffe066" strokeWidth="1.7" />
    </>
  ),
  scaleNuTool: (
    <>
      <rect x="3.5" y="12.5" width="6.5" height="7" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.15" />
      <rect x="12" y="4.5" width="8.5" height="15" stroke="#74f2b0" strokeDasharray="2 1.8" strokeWidth="1.5" />
      <path d="M16.2 10V6.5m-2 2 2-2 2 2" stroke="#ffe066" strokeWidth="1.5" />
    </>
  ),
  orientTool: (
    <>
      <path d="M4 17 9 7l5 10z" fill="#4fa8f0" fillOpacity="0.85" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="M13 8l6-3v8" stroke="#74f2b0" strokeWidth="1.8" />
      <path d="M8.5 11.5h6" stroke="#ffe066" strokeWidth="1.6" />
    </>
  ),
  alignTool: (
    <>
      <line x1="4" y1="4" x2="4" y2="20" stroke="#ffe066" strokeWidth="2" />
      <rect x="6.5" y="5.5" width="12" height="4.8" rx="0.8" fill="#4fa8f0" fillOpacity="0.92" stroke="#d6eeff" strokeWidth="1.1" />
      <rect x="6.5" y="13.2" width="8.5" height="4.8" rx="0.8" fill="#74f2b0" fillOpacity="0.88" stroke="#144d32" strokeWidth="1.1" />
    </>
  ),
  distributeTool: (
    <>
      <line x1="3.5" y1="4" x2="3.5" y2="20" stroke="#ffe066" strokeWidth="1.6" />
      <line x1="20.5" y1="4" x2="20.5" y2="20" stroke="#ffe066" strokeWidth="1.6" />
      <rect x="7" y="7" width="3.8" height="10" rx="0.6" fill="#4fa8f0" stroke="#d6eeff" strokeWidth="1" />
      <rect x="13.2" y="7" width="3.8" height="10" rx="0.6" fill="#74f2b0" stroke="#144d32" strokeWidth="1" />
    </>
  ),
  setPtTool: (
    <>
      <path d="M4 18h16M12 4v14" stroke="#8ca0b8" strokeDasharray="2 1.8" strokeWidth="1.25" />
      <circle cx="12" cy="12" r="3" fill="#ffe066" stroke="#1b1c20" strokeWidth="1" />
      <path d="M12 4l-2 2.4h4z" fill="#6ec0ff" stroke="none" />
    </>
  ),
  twistTool: (
    <>
      <path d="M6.5 4h11l-9 8 9 8h-11l9-8z" fill="#4fa8f0" fillOpacity="0.82" stroke="#d6eeff" strokeWidth="1.25" />
      <path d="M5 12c2.5-2.5 11.5-2.5 14 0" stroke="#ffe066" strokeWidth="1.5" />
    </>
  ),
  bendTool: (
    <>
      <path d="M5 19V7" stroke="#8ca0b8" strokeDasharray="2.2 1.8" strokeWidth="1.4" />
      <path d="M5 19C5 10 10.5 5 19 5" stroke="#74f2b0" strokeWidth="2.4" />
      <path d="M15.5 3.5L19 5l-2 3" stroke="#ffe066" strokeWidth="1.6" />
    </>
  ),
  taperTool: (
    <>
      <polygon points="4.5,19 8.5,5 15.5,5 19.5,19" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.25" />
      <path d="M8.5 5h7" stroke="#ffe066" strokeWidth="1.6" />
    </>
  ),
  stretchTool: (
    <>
      <rect x="4" y="7" width="8.5" height="10" rx="1" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M12.5 12h8M17.5 9l3 3-3 3" stroke="#74f2b0" strokeWidth="2" />
    </>
  ),
  flowSrfTool: (
    <>
      <path d="M3 16c4-6 14-6 18 0" stroke="#6ec0ff" strokeWidth="1.9" />
      <path d="M5 10c4-4 10-4 14 0" stroke="#74f2b0" strokeWidth="1.8" />
      <path d="M16 7.5 19 10l-3 1.5" stroke="#ffe066" strokeWidth="1.5" />
    </>
  ),
  arrayGrid: (
    <>
      <rect x="3.5" y="3.5" width="7" height="7" rx="1" fill="#4fa8f0" fillOpacity="0.92" stroke="#d6eeff" strokeWidth="1.1" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="1" fill="#74f2b0" fillOpacity="0.88" stroke="#144d32" strokeWidth="1.1" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="1" fill="#74f2b0" fillOpacity="0.88" stroke="#144d32" strokeWidth="1.1" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="1" fill="#74f2b0" fillOpacity="0.88" stroke="#144d32" strokeWidth="1.1" />
    </>
  ),
  arrayCrvTool: (
    <>
      <path d="M3 17C7 8 15 6 21 9" stroke="#ffe066" strokeWidth="1.6" />
      <circle cx="5.5" cy="13.5" r="2.2" fill="#4fa8f0" stroke="#d6eeff" strokeWidth="1" />
      <circle cx="11.5" cy="9" r="2.2" fill="#74f2b0" stroke="#144d32" strokeWidth="1" />
      <circle cx="18.2" cy="8.2" r="2.2" fill="#74f2b0" stroke="#144d32" strokeWidth="1" />
    </>
  ),

  // ── Select / View / CPlane / Layout / Visibility ───────────────────────
  selNone: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="2" stroke="#8ca0b8" strokeDasharray="2.5 2" strokeWidth="1.5" />
      <path d="M7.5 7.5l9 9M16.5 7.5l-9 9" stroke="#ff726b" strokeWidth="2" />
    </>
  ),
  selLast: (
    <>
      <path d="M5.5 12a6.5 6.5 0 1 1 2.2 5" stroke="#9ec5ff" strokeWidth="1.9" />
      <path d="M5 7v5h5" stroke="#9ec5ff" strokeWidth="1.9" />
      <circle cx="12" cy="12" r="2.4" fill="#ffe066" stroke="none" />
    </>
  ),
  selInvert: (
    <>
      <rect x="3.5" y="5.5" width="9" height="13" rx="1" fill="#ffe066" fillOpacity="0.9" stroke="#1b1c20" strokeWidth="1" />
      <rect x="11.5" y="5.5" width="9" height="13" rx="1" stroke="#9ec5ff" strokeWidth="1.5" />
    </>
  ),
  selCrv: (
    <>
      <path d="M3.5 17C7 8 15 6 20.5 11" stroke="#ffe066" strokeWidth="2.1" />
      <path d="M13 13l7 3.5-3.2 1-1 3.2z" fill="#eef3fa" stroke="#1b1c20" strokeWidth="0.9" />
    </>
  ),
  selSrf: (
    <>
      <polygon points="3,16 7.5,6 18.5,6 14,16" fill="#4fa8f0" fillOpacity="0.9" stroke="#ffe066" strokeWidth="1.35" />
      <path d="M14 13l7 3.5-3 1-1 3z" fill="#eef3fa" stroke="#1b1c20" strokeWidth="0.8" />
    </>
  ),
  selMesh: (
    <>
      <polygon points="10.5,3.5 17.5,10.5 10.5,17.5 3.5,10.5" fill="#b459d1" fillOpacity="0.88" stroke="#ffe066" strokeWidth="1.2" />
      <path d="M13.5 13.5l7 3.5-3 1-1 3z" fill="#eef3fa" stroke="#1b1c20" strokeWidth="0.8" />
    </>
  ),
  selSubd: (
    <>
      <rect x="3.5" y="4.5" width="12.5" height="12.5" rx="3.4" fill="#2cc7c7" fillOpacity="0.92" stroke="#ffe066" strokeWidth="1.25" />
      <path d="M13.5 13.5l7 3.5-3 1-1 3z" fill="#eef3fa" stroke="#1b1c20" strokeWidth="0.8" />
    </>
  ),
  selGroup: (
    <>
      <rect x="3.5" y="3.5" width="14.5" height="14.5" rx="1.4" stroke="#ffe066" strokeDasharray="2.4 2" strokeWidth="1.4" />
      <rect x="6" y="6" width="4.5" height="4.5" fill="#4fa8f0" stroke="none" />
      <path d="M13.5 13.5l7 3.5-3 1-1 3z" fill="#eef3fa" stroke="#1b1c20" strokeWidth="0.8" />
    </>
  ),
  selBlock: (
    <>
      <polygon points="10,3.5 16.5,7 16.5,14 10,17.5 3.5,14 3.5,7" fill="#74f2b0" fillOpacity="0.85" stroke="#ffe066" strokeWidth="1.2" />
      <path d="M13.5 13.5l7 3.5-3 1-1 3z" fill="#eef3fa" stroke="#1b1c20" strokeWidth="0.8" />
    </>
  ),
  viewTop: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="1.8" stroke="#6ec0ff" strokeWidth="1.6" fill="rgba(79, 168, 240, 0.2)" />
      <path d="M3.5 9h17" stroke="#6ec0ff" strokeWidth="1.2" />
      <rect x="7" y="11.5" width="10" height="5.5" fill="#4fa8f0" stroke="none" />
    </>
  ),
  viewFront: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="1.8" stroke="#74f2b0" strokeWidth="1.6" fill="rgba(116, 242, 176, 0.16)" />
      <rect x="7" y="8" width="10" height="9" fill="#74f2b0" fillOpacity="0.82" stroke="none" />
    </>
  ),
  viewRight: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="1.8" stroke="#ff726b" strokeWidth="1.6" fill="rgba(255, 114, 107, 0.16)" />
      <rect x="8.5" y="7" width="7" height="10" fill="#ff726b" fillOpacity="0.82" stroke="none" />
    </>
  ),
  viewPersp: (
    <>
      <path d="M3.5 8 12 3.5 20.5 8v8L12 20.5 3.5 16z" fill="#4fa8f0" fillOpacity="0.32" stroke="#6ec0ff" strokeWidth="1.5" />
      <path d="M3.5 8 12 12.5 20.5 8M12 12.5v8" stroke="#d8efff" strokeWidth="1.25" />
    </>
  ),
  namedViewTool: (
    <>
      <path d="M5.5 3.5h13v17L12 16l-6.5 4.5z" fill="#4fa8f0" fillOpacity="0.86" stroke="#d6eeff" strokeWidth="1.25" />
      <circle cx="12" cy="9.5" r="2.1" fill="#ffe066" stroke="none" />
    </>
  ),
  turntableTool: (
    <>
      <ellipse cx="12" cy="14.5" rx="8.5" ry="4" stroke="#6ec0ff" strokeWidth="1.7" />
      <path d="M12 3.5v8.5M9 7l3-3.5L15 7" stroke="#ffe066" strokeWidth="1.9" />
    </>
  ),
  cplaneNamed: (
    <>
      <path d="M3 16.5 9.5 11.5h11.5L14.5 16.5z" fill="#4fa8f0" fillOpacity="0.55" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="M15 4h5v9l-2.5-1.8L15 13z" fill="#ffe066" stroke="#1b1c20" strokeWidth="0.8" />
    </>
  ),
  layoutSheet: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="1.6" fill="rgba(238, 243, 250, 0.14)" stroke="#eef3fa" strokeWidth="1.6" />
      <rect x="5.5" y="6.8" width="7.5" height="6.2" fill="#4fa8f0" fillOpacity="0.75" stroke="none" />
      <rect x="14.5" y="6.8" width="4" height="10.4" fill="#74f2b0" fillOpacity="0.6" stroke="none" />
      <line x1="5.5" y1="15.8" x2="13" y2="15.8" stroke="#ffe066" strokeWidth="1.5" />
    </>
  ),
  detailView: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="1.6" stroke="#9ec5ff" strokeWidth="1.5" />
      <rect x="7" y="7.5" width="10" height="9" fill="#4fa8f0" fillOpacity="0.78" stroke="#ffe066" strokeWidth="1.4" />
    </>
  ),
  isolateTool: (
    <>
      <circle cx="12" cy="12" r="8" stroke="#ffe066" strokeDasharray="3 2" strokeWidth="1.6" />
      <rect x="8.5" y="8.5" width="7" height="7" rx="1" fill="#4fa8f0" stroke="#d6eeff" strokeWidth="1.1" />
    </>
  ),
  gridToggle: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="1.2" stroke="#8ca0b8" strokeWidth="1.4" />
      <path d="M9.2 3.5v17M14.8 3.5v17M3.5 9.2h17M3.5 14.8h17" stroke="#6ec0ff" strokeWidth="1.2" />
    </>
  ),
  orthoToggle: (
    <>
      <path d="M5 19V5M5 19h14" stroke="#eef3fa" strokeWidth="2.1" />
      <path d="M5 14h5v5" stroke="#74f2b0" fill="rgba(116, 242, 176, 0.28)" strokeWidth="1.6" />
    </>
  ),

  // ── Curve / Surface / Solid / SubD / Mesh Extras ───────────────────────
  helixCrv: (
    <>
      <line x1="12" y1="2.5" x2="12" y2="21.5" stroke="#8ca0b8" strokeDasharray="2 1.8" strokeWidth="1.2" />
      <path d="M5.5 18c0 4 13 1 13-3.5S5.5 10 5.5 13.5 18.5 12 18.5 8 5.5 4.5 5.5 7.5 18.5 6 18.5 4" stroke="#6ec0ff" strokeWidth="1.9" />
    </>
  ),
  ellipseCrv: (
    <>
      <ellipse cx="12" cy="12" rx="9.2" ry="5.5" stroke="#eef3fa" strokeWidth="1.9" />
      <circle cx="7.5" cy="12" r="1.4" fill="#ffe066" stroke="none" />
      <circle cx="16.5" cy="12" r="1.4" fill="#ffe066" stroke="none" />
    </>
  ),
  spiralCrv: (
    <path d="M12.5 12c0-2.8-4.5-2.8-4.5.8 0 5.2 9.5 4.5 9.5-1C17.5 3.5 4 4.2 4 12.6c0 6.2 6.5 8.5 12.2 7" stroke="#eef3fa" strokeWidth="1.9" />
  ),
  parabolaCrv: (
    <>
      <path d="M4.5 5.5q7.5 22 15 0" stroke="#eef3fa" strokeWidth="2" />
      <circle cx="12" cy="11.5" r="1.8" fill="#ffe066" stroke="none" />
    </>
  ),
  catenaryCrv: (
    <>
      <path d="M3.5 6c2 14.5 15 14.5 17 0" stroke="#eef3fa" strokeWidth="2" />
      <circle cx="3.5" cy="6" r="1.7" fill="#ffe066" stroke="none" />
      <circle cx="20.5" cy="6" r="1.7" fill="#ffe066" stroke="none" />
    </>
  ),
  blendCrv: (
    <>
      <path d="M3 18l4.5-6M21 6l-4.5 6" stroke="#eef3fa" strokeWidth="1.9" />
      <path d="M7.5 12C10.5 8 13.5 16 16.5 12" stroke="#74f2b0" strokeWidth="2.1" />
    </>
  ),
  rebuildTool: (
    <>
      <path d="M3 17C7 7 14 7 21 15" stroke="#6ec0ff" strokeWidth="1.9" />
      <circle cx="5.5" cy="12" r="1.6" fill="#ffe066" stroke="none" />
      <circle cx="10.5" cy="8.2" r="1.6" fill="#ffe066" stroke="none" />
      <circle cx="15.8" cy="10" r="1.6" fill="#ffe066" stroke="none" />
      <circle cx="19.5" cy="13.8" r="1.6" fill="#ffe066" stroke="none" />
    </>
  ),
  elmoTool: (
    <>
      <path d="M3.5 17.5C6.5 10 12 9 19.5 11" stroke="#6ec0ff" strokeWidth="2" />
      <path d="M16 4l1 2.5L19.5 7.5 17 8.5 16 11l-1-2.5L12.5 7.5 15 6.5z" fill="#ffe066" stroke="none" />
    </>
  ),
  inflateCrv: (
    <>
      <path d="M4 17q8-12 16 0" stroke="#74f2b0" strokeWidth="2" />
      <path d="M4 17h16" stroke="#8ca0b8" strokeDasharray="2 1.8" strokeWidth="1.3" />
      <path d="M12 11.2V5.5m-2.2 2.2L12 5.5l2.2 2.2" stroke="#ffe066" strokeWidth="1.6" />
    </>
  ),
  stretchCrv: (
    <>
      <path d="M4 15q5-9 10-3" stroke="#eef3fa" strokeWidth="1.9" />
      <path d="M14 12h6.5m-2.5-2.5 2.5 2.5-2.5 2.5" stroke="#74f2b0" strokeWidth="1.9" />
    </>
  ),
  extendCrv: (
    <>
      <line x1="19" y1="4" x2="19" y2="20" stroke="#ffe066" strokeWidth="1.8" />
      <path d="M3.5 16 12 11" stroke="#eef3fa" strokeWidth="2" />
      <path d="M12 11l6.5-3.8" stroke="#74f2b0" strokeDasharray="2 1.8" strokeWidth="1.9" />
    </>
  ),
  divideCrv: (
    <>
      <path d="M3.5 16C7.5 7 16.5 7 20.5 16" stroke="#eef3fa" strokeWidth="1.9" />
      <circle cx="5.5" cy="13" r="1.7" fill="#ffe066" stroke="none" />
      <circle cx="12" cy="9.2" r="1.7" fill="#ffe066" stroke="none" />
      <circle cx="18.5" cy="13" r="1.7" fill="#ffe066" stroke="none" />
    </>
  ),
  projectCrv: (
    <>
      <path d="M3 17.5 8 11.5h13l-5 6z" fill="#4fa8f0" fillOpacity="0.82" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="M6 6.5h12" stroke="#ffe066" strokeWidth="1.9" />
      <path d="M12 6.8v6.5m-2.2-2.2L12 13.3l2.2-2.2" stroke="#74f2b0" strokeWidth="1.6" />
    </>
  ),
  pullCrv: (
    <>
      <path d="M3 16.5q9-6 18 0l-3 3.5q-6-4-12 0z" fill="#4fa8f0" fillOpacity="0.82" stroke="#d6eeff" strokeWidth="1.1" />
      <path d="M12 14V4.5m-2.5 2.5L12 4.5l2.5 2.5" stroke="#ffe066" strokeWidth="1.8" />
    </>
  ),
  dupEdge: (
    <>
      <polygon points="3.5,16 8,6 19.5,6 15,16" fill="#4fa8f0" fillOpacity="0.72" stroke="#8ca0b8" strokeWidth="1.1" />
      <path d="M8 6h11.5" stroke="#ffe066" strokeWidth="2.4" />
    </>
  ),
  dupBorder: (
    <polygon points="3.5,16 8,6 19.5,6 15,16" fill="#4fa8f0" fillOpacity="0.58" stroke="#ffe066" strokeWidth="2.1" />
  ),
  networkSrf: (
    <>
      <path d="M3.5 16.5q4-9 8.5-4t8.5-5l-3.5 11q-6.5-2-13.5-2z" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M6 12.5q6.5-1 12.5 1M10.5 9.5l-1 8M15 9l-1 8.5" stroke="#193857" strokeWidth="1.1" />
    </>
  ),
  patchSrf: (
    <>
      <path d="M4 16q3-9 8-9t8 9q-8 3-16 0z" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.2" />
      <circle cx="9" cy="11.5" r="1.4" fill="#ffe066" stroke="none" />
      <circle cx="15" cy="11.5" r="1.4" fill="#ffe066" stroke="none" />
      <circle cx="12" cy="14.5" r="1.4" fill="#ffe066" stroke="none" />
    </>
  ),
  matchSrf: (
    <>
      <polygon points="2.5,16 6,7 11,7 7.5,16" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.1" />
      <polygon points="13,16 16.5,7 21.5,7 18,16" fill="#74f2b0" fillOpacity="0.85" stroke="#144d32" strokeWidth="1.1" />
      <path d="M9.5 11.5h5" stroke="#ffe066" strokeWidth="2" />
    </>
  ),
  fitSrf: (
    <>
      <path d="M3.5 17C7 8 15 6 20.5 14l-3 4c-5-2-9.5-1.5-14-1z" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M5 10l5-3 6 1 3 4" stroke="#ffe066" strokeDasharray="2 1.6" strokeWidth="1.3" />
    </>
  ),
  flattenSrf: (
    <>
      <path d="M3.5 10.5q4-4 8.5 0t8.5-2" stroke="#6ec0ff" strokeDasharray="2 1.8" strokeWidth="1.4" />
      <path d="M3.5 17h17" stroke="#74f2b0" strokeWidth="2.4" />
      <path d="M12 10.5v5.5" stroke="#ffe066" strokeWidth="1.5" />
    </>
  ),
  mergeSrf: (
    <>
      <path d="M3 16 6.5 7h14.5l-3.5 9z" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.2" />
      <line x1="12" y1="7" x2="10.2" y2="16" stroke="#74f2b0" strokeDasharray="2 1.6" strokeWidth="1.5" />
    </>
  ),
  softTransform: (
    <>
      <path d="M3 17.5C7 17.5 8.5 8.5 12 8.5s5 9 9 9" fill="#b459d1" fillOpacity="0.72" stroke="#e8c6f5" strokeWidth="1.3" />
      <path d="M12 8.5V3.5m-2.2 2.2L12 3.5l2.2 2.2" stroke="#74f2b0" strokeWidth="1.8" />
    </>
  ),
  filletSrf: (
    <>
      <path d="M3 16V7h5v9h8V7h5v9z" fill="#4fa8f0" fillOpacity="0.88" stroke="#d6eeff" strokeWidth="1.15" />
      <path d="M8 10a4 4 0 0 0 8 0" stroke="#74f2b0" strokeWidth="2" />
    </>
  ),
  blendSrf: (
    <>
      <rect x="3" y="7" width="5.5" height="10" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.1" />
      <rect x="15.5" y="7" width="5.5" height="10" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.1" />
      <path d="M8.5 8.5c2.5 2 4.5 2 7 0M8.5 15.5c2.5-2 4.5-2 7 0" stroke="#74f2b0" strokeWidth="1.9" />
    </>
  ),
  unrollSrf: (
    <>
      <path d="M3 17 8 7l6 3 6-3-5 10z" fill="#4fa8f0" fillOpacity="0.86" stroke="#d6eeff" strokeWidth="1.2" />
      <path d="M8 7l6 10" stroke="#ffe066" strokeDasharray="2 1.6" strokeWidth="1.4" />
    </>
  ),
  createSolid: (
    <>
      <path d="M3.5 8 12 3.5 20.5 8v8L12 20.5 3.5 16z" fill="#4fa8f0" fillOpacity="0.94" stroke="#d8efff" strokeWidth="1.2" />
      <path d="M8 12l2.6 2.6L16 9.2" stroke="#74f2b0" strokeWidth="2.2" />
    </>
  ),
  filletEdge: (
    <>
      <path d="M3.5 17 8.5 5H17a3.5 3.5 0 0 1 3.5 3.5V17z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.15" />
      <path d="M16 5a4.5 4.5 0 0 1 4.5 4.5" stroke="#74f2b0" strokeWidth="2.2" />
    </>
  ),
  chamferEdge: (
    <>
      <path d="M3.5 17 8.5 5H16l4.5 4.5V17z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.15" />
      <path d="M16 5l4.5 4.5" stroke="#ffe066" strokeWidth="2.3" />
    </>
  ),
  blendEdge: (
    <>
      <path d="M3.5 17 8.5 5H15c3.5 0 5.5 2.5 5.5 6v6z" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.15" />
      <path d="M14.5 5c4 1 6 3.5 6 7" stroke="#ffe066" strokeWidth="2" />
    </>
  ),
  edgeContinuity: (
    <>
      <path d="M3 16c4-2 6-3 9-4s5-2 9-4" stroke="#6ec0ff" strokeWidth="2" />
      <path d="M6 10l1 4M12 6v6M18 4l1 4" stroke="#ffe066" strokeWidth="1.5" />
    </>
  ),
  ellipsoidSolid: (
    <>
      <ellipse cx="12" cy="12" rx="9" ry="5.8" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.2" />
      <ellipse cx="12" cy="12" rx="9" ry="2.2" stroke="#193857" strokeWidth="1" strokeDasharray="2 1.8" />
    </>
  ),
  pyramidSolid: (
    <>
      <polygon points="3.5,17 12,3.5 20.5,17 12,20.5" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.2" />
      <line x1="12" y1="3.5" x2="12" y2="20.5" stroke="#193857" strokeWidth="1.25" />
    </>
  ),
  wireCut: (
    <>
      <path d="M4 16 9 6h11l-5 10z" fill="#4fa8f0" fillOpacity="0.9" stroke="#d8efff" strokeWidth="1.15" />
      <line x1="6" y1="19" x2="18.5" y2="3.5" stroke="#ff726b" strokeWidth="2" />
    </>
  ),
  mergeCoplanar: (
    <>
      <rect x="3.5" y="6" width="17" height="12" rx="1" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.2" />
      <line x1="12" y1="6" x2="12" y2="18" stroke="#193857" strokeDasharray="2 1.8" strokeWidth="1.2" />
    </>
  ),
  booleanSplit: (
    <>
      <rect x="3" y="7" width="8" height="11" rx="1" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.1" />
      <rect x="13" y="6" width="8" height="11" rx="1" fill="#74f2b0" fillOpacity="0.88" stroke="#144d32" strokeWidth="1.1" />
      <line x1="12" y1="3" x2="12" y2="21" stroke="#ffe066" strokeDasharray="2 1.8" strokeWidth="1.5" />
    </>
  ),
  subdTorus: (
    <>
      <ellipse cx="12" cy="12" rx="9" ry="6" fill="#2cc7c7" fillOpacity="0.92" stroke="#c8ffff" strokeWidth="1.2" />
      <ellipse cx="12" cy="12" rx="3.8" ry="2.2" fill="#1e2229" stroke="#125656" strokeWidth="1.2" />
    </>
  ),
  subdCone: (
    <>
      <path d="M5 17.5 12 3.5l7 14c0 2.2-14 2.2-14 0z" fill="#2cc7c7" fillOpacity="0.92" stroke="#c8ffff" strokeWidth="1.2" />
      <path d="M12 3.5v16M7.5 12h9" stroke="#125656" strokeWidth="1.1" />
    </>
  ),
  subdExtrude: (
    <>
      <rect x="4" y="9" width="16" height="10" rx="2.8" fill="#2cc7c7" fillOpacity="0.9" stroke="#c8ffff" strokeWidth="1.2" />
      <path d="M12 10V3m-2.8 2.8L12 3l2.8 2.8" stroke="#74f2b0" strokeWidth="1.9" />
    </>
  ),
  subdInset: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="3" fill="#2cc7c7" fillOpacity="0.82" stroke="#c8ffff" strokeWidth="1.2" />
      <rect x="8" y="8.5" width="8" height="7" rx="1.6" fill="#125656" stroke="#ffe066" strokeWidth="1.3" />
    </>
  ),
  subdBevel: (
    <>
      <polygon points="5,18 5,8 10,4 19,4 19,18" fill="#2cc7c7" fillOpacity="0.92" stroke="#c8ffff" strokeWidth="1.2" />
      <path d="M5 8l5-4" stroke="#ffe066" strokeWidth="2.1" />
    </>
  ),
  subdReflect: (
    <>
      <line x1="12" y1="3" x2="12" y2="21" stroke="#ffe066" strokeDasharray="2 1.8" strokeWidth="1.5" />
      <rect x="3.5" y="7" width="6.5" height="10" rx="2" fill="#2cc7c7" fillOpacity="0.92" stroke="#c8ffff" strokeWidth="1.1" />
      <rect x="14" y="7" width="6.5" height="10" rx="2" fill="#2cc7c7" fillOpacity="0.45" stroke="#c8ffff" strokeWidth="1.1" />
    </>
  ),
  subdTab: (
    <>
      <rect x="3.5" y="5" width="8" height="14" fill="#2cc7c7" fillOpacity="0.8" stroke="#c8ffff" strokeWidth="1.1" />
      <rect x="12.5" y="5" width="8" height="14" rx="4" fill="#2cc7c7" fillOpacity="0.92" stroke="#c8ffff" strokeWidth="1.1" />
    </>
  ),
  toNurbs: (
    <>
      <rect x="3.5" y="5" width="7.5" height="14" rx="2.5" fill="#2cc7c7" fillOpacity="0.88" stroke="#c8ffff" strokeWidth="1.1" />
      <rect x="13" y="5" width="7.5" height="14" fill="#4fa8f0" fillOpacity="0.92" stroke="#d8efff" strokeWidth="1.1" />
      <path d="M10.5 12h3.5" stroke="#ffe066" strokeWidth="1.9" />
    </>
  ),
  fillSubd: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="3" fill="#2cc7c7" fillOpacity="0.9" stroke="#c8ffff" strokeWidth="1.2" />
      <circle cx="12" cy="12" r="3.6" fill="#74f2b0" stroke="#125656" strokeWidth="1.2" />
    </>
  ),
  subdCrease: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="3" fill="#2cc7c7" fillOpacity="0.9" stroke="#c8ffff" strokeWidth="1.2" />
      <line x1="12" y1="5" x2="12" y2="19" stroke="#ffe066" strokeWidth="2.3" />
    </>
  ),
  insertEdge: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="2.2" fill="#2cc7c7" fillOpacity="0.84" stroke="#c8ffff" strokeWidth="1.15" />
      <line x1="12" y1="5" x2="12" y2="19" stroke="#74f2b0" strokeDasharray="2 1.5" strokeWidth="1.9" />
    </>
  ),
  knifeTool: (
    <>
      <path d="M4 18 15 7l4 4L8 22z" fill="#e6edf7" stroke="#8592a6" strokeWidth="1" />
      <path d="M15 7l3.5-3.5 2 2L17 9z" fill="#ff726b" stroke="none" />
    </>
  ),
  bridgeTool: (
    <>
      <rect x="2.8" y="8" width="5.5" height="9" rx="1" fill="#2cc7c7" stroke="#c8ffff" strokeWidth="1" />
      <rect x="15.7" y="8" width="5.5" height="9" rx="1" fill="#2cc7c7" stroke="#c8ffff" strokeWidth="1" />
      <path d="M8.3 10.5h7.4M8.3 14.5h7.4" stroke="#ffe066" strokeWidth="1.9" />
    </>
  ),
  meshBox: (
    <>
      <path d="M3.5 7.5 12 3.2 20.5 7.5v9L12 20.8l-8.5-4.3z" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.15" />
      <path d="M3.5 7.5 12 11.8l8.5-4.3M12 11.8v9M3.5 7.5 12 20.8M20.5 7.5 12 20.8" stroke="#3c1b4a" strokeWidth="1" />
    </>
  ),
  meshSphere: (
    <>
      <circle cx="12" cy="12" r="8.5" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.15" />
      <path d="M4 12h16M12 3.5v17M6 6.5l12 11M18 6.5l-12 11" stroke="#3c1b4a" strokeWidth="0.95" />
    </>
  ),
  meshCylinder: (
    <>
      <path d="M5 7v10c0 2.2 14 2.2 14 0V7" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.15" />
      <ellipse cx="12" cy="7" rx="7" ry="2.5" fill="#c77de0" stroke="#e8c6f5" strokeWidth="1" />
      <path d="M12 9.5v9.5M6 8.5l12 8.5" stroke="#3c1b4a" strokeWidth="0.95" />
    </>
  ),
  meshCone: (
    <>
      <path d="M5 17.5 12 3.5l7 14c0 2.2-14 2.2-14 0z" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.15" />
      <path d="M12 3.5v15.5M8.5 10.5l7 6" stroke="#3c1b4a" strokeWidth="0.95" />
    </>
  ),
  meshTorus: (
    <>
      <ellipse cx="12" cy="12" rx="9" ry="6" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.15" />
      <ellipse cx="12" cy="12" rx="3.8" ry="2.2" fill="#1e2229" stroke="#3c1b4a" strokeWidth="1.2" />
    </>
  ),
  meshPlane: (
    <>
      <polygon points="3,16 7.5,6.5 21,6.5 16.5,16" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.15" />
      <path d="M7.5 6.5 16.5 16M21 6.5 3 16" stroke="#3c1b4a" strokeWidth="1.05" />
    </>
  ),
  meshFromPts: (
    <>
      <polygon points="3.5,16 12,4.5 20.5,16" fill="#b459d1" fillOpacity="0.72" stroke="#e8c6f5" strokeWidth="1.1" />
      <circle cx="3.5" cy="16" r="1.7" fill="#ffe066" stroke="none" />
      <circle cx="12" cy="4.5" r="1.7" fill="#ffe066" stroke="none" />
      <circle cx="20.5" cy="16" r="1.7" fill="#ffe066" stroke="none" />
    </>
  ),
  shrinkWrap: (
    <>
      <circle cx="12" cy="12" r="5" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1" />
      <rect x="4" y="4" width="16" height="16" rx="6" stroke="#c678e8" strokeDasharray="2.4 1.8" strokeWidth="1.8" />
    </>
  ),
  extrudeMesh: (
    <>
      <polygon points="4,15 12,11 20,15 12,19" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.1" />
      <path d="M12 12V3.5m-2.8 2.8L12 3.5l2.8 2.8" stroke="#74f2b0" strokeWidth="1.9" />
    </>
  ),
  meshRepair: (
    <>
      <polygon points="12,3.5 20,12 12,20.5 4,12" fill="#b459d1" fillOpacity="0.88" stroke="#e8c6f5" strokeWidth="1.15" />
      <path d="M9 12h6M12 9v6" stroke="#74f2b0" strokeWidth="2.1" />
    </>
  ),
  fillHoles: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="1.5" fill="#b459d1" fillOpacity="0.88" stroke="#e8c6f5" strokeWidth="1.15" />
      <circle cx="12" cy="12" r="3.6" fill="#74f2b0" stroke="#144d32" strokeWidth="1.2" />
    </>
  ),
  reduceMesh: (
    <>
      <polygon points="3.5,17 12,4 20.5,17" fill="#b459d1" fillOpacity="0.88" stroke="#e8c6f5" strokeWidth="1.2" />
      <path d="M12 10.5v6.5" stroke="#3c1b4a" strokeWidth="1.1" />
    </>
  ),
  weldTool: (
    <>
      <path d="M3.5 16L10 9M14 9l6.5 7" stroke="#c678e8" strokeWidth="2" />
      <circle cx="12" cy="10" r="2.6" fill="#ffe066" stroke="#1b1c20" strokeWidth="0.9" />
    </>
  ),
  unweldTool: (
    <>
      <path d="M3.5 16L9.5 9M14.5 9l6 7" stroke="#c678e8" strokeWidth="2" />
      <line x1="12" y1="4.5" x2="12" y2="17" stroke="#ff726b" strokeDasharray="2 1.8" strokeWidth="1.7" />
    </>
  ),
  mergeFaces: (
    <>
      <rect x="3.5" y="6" width="17" height="12" rx="1" fill="#b459d1" fillOpacity="0.9" stroke="#e8c6f5" strokeWidth="1.2" />
      <line x1="12" y1="6" x2="12" y2="18" stroke="#ffe066" strokeDasharray="2 1.8" strokeWidth="1.3" />
    </>
  ),

  // ── Drafting / Render / Analyze / AI ───────────────────────────────────
  dimLinear: (
    <>
      <path d="M4.5 7v11M19.5 7v11" stroke="#8ca0b8" strokeWidth="1.4" />
      <path d="M4.5 12.5h15m-12.5-2-2.5 2 2.5 2m10-4 2.5 2-2.5 2" stroke="#ffe066" strokeWidth="1.65" />
    </>
  ),
  dimAligned: (
    <>
      <path d="M4 16.5L16.5 4" stroke="#ffe066" strokeWidth="1.8" />
      <path d="M4 13v3.5h3.5M13 4h3.5v3.5" stroke="#6ec0ff" strokeWidth="1.6" />
    </>
  ),
  dimAngle: (
    <>
      <path d="M4 19h16M4 19L15 5" stroke="#eef3fa" strokeWidth="1.7" />
      <path d="M12.5 19a8 8 0 0 0-3.2-6.4" stroke="#ffe066" strokeWidth="1.9" />
    </>
  ),
  dimRadius: (
    <>
      <circle cx="12" cy="12" r="8" stroke="#8ca0b8" strokeWidth="1.5" />
      <path d="M12 12l5.8-5.2m-3-.2 3 .2-.3 3" stroke="#ffe066" strokeWidth="1.8" />
      <circle cx="12" cy="12" r="1.5" fill="#6ec0ff" stroke="none" />
    </>
  ),
  dimDiameter: (
    <>
      <circle cx="12" cy="12" r="8" stroke="#8ca0b8" strokeWidth="1.5" />
      <path d="M5.5 16.5l13-9" stroke="#ffe066" strokeWidth="1.9" />
    </>
  ),
  leaderTool: (
    <>
      <path d="M4 19l6.5-10h9.5" stroke="#ffe066" strokeWidth="1.8" />
      <circle cx="4" cy="19" r="1.8" fill="#6ec0ff" stroke="none" />
    </>
  ),
  textTool: (
    <path d="M5 6h14M12 6v13M8.5 19h7" stroke="#eef3fa" strokeWidth="2.1" />
  ),
  dotTool: (
    <>
      <circle cx="12" cy="12" r="6.8" fill="#4fa8f0" stroke="#d8efff" strokeWidth="1.3" />
      <circle cx="12" cy="12" r="2.2" fill="#ffe066" stroke="none" />
    </>
  ),
  hatchTool: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="1.2" stroke="#eef3fa" strokeWidth="1.5" />
      <path d="M3.5 10l5.5-5.5M3.5 16 15 4.5M7 19.5 20.5 6M13 19.5l7.5-7.5" stroke="#ffe066" strokeWidth="1.35" />
    </>
  ),
  centermarkTool: (
    <>
      <circle cx="12" cy="12" r="6.5" stroke="#6ec0ff" strokeWidth="1.4" />
      <path d="M12 2.5v19M2.5 12h19" stroke="#ffe066" strokeWidth="1.4" />
    </>
  ),
  revCloud: (
    <path d="M6.5 17a3 3 0 0 1-.5-5.8A4 4 0 0 1 13.5 7a3.5 3.5 0 0 1 5.5 3.2A3 3 0 0 1 18 17z" stroke="#ff726b" fill="rgba(255, 114, 107, 0.16)" strokeWidth="1.7" />
  ),
  contourTool: (
    <>
      <path d="M3.5 7.5q8.5-4 17 0M3.5 12q8.5-4 17 0M3.5 16.5q8.5-4 17 0" stroke="#6ec0ff" strokeWidth="1.7" />
    </>
  ),
  sectionTool: (
    <>
      <path d="M4 16 9 6h11l-5 10z" fill="#4fa8f0" fillOpacity="0.45" stroke="#6ec0ff" strokeWidth="1.3" />
      <line x1="2.5" y1="11.5" x2="21.5" y2="11.5" stroke="#ffe066" strokeWidth="2.1" />
    </>
  ),
  silhouetteTool: (
    <path d="M5 18V9l7-5 7 5v9z" stroke="#eef3fa" fill="rgba(79, 168, 240, 0.2)" strokeWidth="1.9" />
  ),
  clippingSection: (
    <>
      <rect x="4" y="5" width="16" height="14" rx="1.2" stroke="#6ec0ff" strokeDasharray="2.4 1.8" strokeWidth="1.5" />
      <line x1="12" y1="2.5" x2="12" y2="21.5" stroke="#ffe066" strokeWidth="2.1" />
    </>
  ),
  printPreview: (
    <>
      <rect x="6" y="3.5" width="12" height="6" fill="#eef3fa" stroke="#8592a6" strokeWidth="1" />
      <rect x="3.5" y="9" width="17" height="8" rx="1.4" fill="#6ec0ff" stroke="#d8efff" strokeWidth="1.1" />
      <rect x="6.5" y="14" width="11" height="6.5" fill="#eef3fa" stroke="#8592a6" strokeWidth="1" />
    </>
  ),
  clearAnnot: (
    <>
      <rect x="4" y="6" width="16" height="12" rx="1.4" stroke="#8ca0b8" strokeWidth="1.4" />
      <path d="M8.5 9l7 6M15.5 9l-7 6" stroke="#ff726b" strokeWidth="2.1" />
    </>
  ),
  pointLight: (
    <>
      <circle cx="12" cy="12" r="4" fill="#ffe066" stroke="#fff3bf" strokeWidth="0.9" />
      <path d="M12 2.8v3M12 18.2v3M2.8 12h3M18.2 12h3M5.5 5.5l2 2M16.5 16.5l2 2M18.5 5.5l-2 2M7.5 16.5l-2 2" stroke="#ffd43b" strokeWidth="1.6" />
    </>
  ),
  spotLight: (
    <>
      <polygon points="5,5 12,10 9,13" fill="#9aa8bc" stroke="#e6edf7" strokeWidth="1" />
      <polygon points="10.5,11.5 20.5,13 13.5,20.5" fill="rgba(255, 224, 102, 0.48)" stroke="#ffe066" strokeWidth="1.3" />
    </>
  ),
  dirLight: (
    <>
      <path d="M4 6h11M11 3.5l4 2.5-4 2.5M4 12h14M14 9.5l4 2.5-4 2.5M4 18h11M11 15.5l4 2.5-4 2.5" stroke="#ffe066" strokeWidth="1.7" />
    </>
  ),
  linearLight: (
    <>
      <line x1="4" y1="18" x2="20" y2="6" stroke="#ffe066" strokeWidth="3.2" />
      <path d="M7 11l-1-2.5M12 7.5l-1-2.5M17 14l1 2.5" stroke="#ffd43b" strokeWidth="1.4" />
    </>
  ),
  rectLight: (
    <>
      <rect x="3.5" y="7" width="17" height="10" rx="1.6" fill="rgba(255, 224, 102, 0.65)" stroke="#fff3bf" strokeWidth="1.4" />
    </>
  ),
  setMaterial: (
    <g transform="rotate(-35 12 12)">
      <rect x="3" y="8.5" width="13.5" height="7" rx="1.4" fill="#eef3fa" stroke="#9aa8bc" strokeWidth="0.9" />
      <rect x="7" y="8.5" width="5" height="7" fill="#e86f2d" stroke="none" />
      <rect x="16.5" y="10" width="3.5" height="4" rx="0.7" fill="#ffffff" stroke="none" />
    </g>
  ),
  uvMapping: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="1.8" fill="#2c3544" stroke="#6ec0ff" strokeWidth="1.2" />
      <rect x="3.5" y="3.5" width="8.5" height="8.5" fill="#eef3fa" stroke="none" />
      <rect x="12" y="12" width="8.5" height="8.5" fill="#4fa8f0" stroke="none" />
    </>
  ),
  batchRender: (
    <>
      <rect x="3" y="5" width="13" height="10" rx="1.2" stroke="#8ca0b8" strokeWidth="1.3" fill="#252c38" />
      <rect x="7.5" y="8.5" width="13.5" height="10.5" rx="1.2" stroke="#6ec0ff" strokeWidth="1.4" fill="#233248" />
      <circle cx="17" cy="12" r="1.6" fill="#ffe066" stroke="none" />
    </>
  ),
  infoWhat: (
    <>
      <circle cx="12" cy="12" r="8.6" fill="#3a7bd5" stroke="#8ec2ff" strokeWidth="1.1" />
      <path d="M12 10.6v5.8" stroke="#ffffff" strokeWidth="2.3" />
      <circle cx="12" cy="7.5" r="1.3" fill="#ffffff" stroke="none" />
    </>
  ),
  volumeTool: (
    <>
      <path d="M3.5 7.5 12 3.2 20.5 7.5v9L12 20.8l-8.5-4.3z" fill="#4fa8f0" fillOpacity="0.88" stroke="#d8efff" strokeWidth="1.2" />
      <path d="M3.5 7.5 12 11.8l8.5-4.3M12 11.8v9" stroke="#193857" strokeWidth="1.15" />
    </>
  ),
  areaTool: (
    <>
      <rect x="4" y="5" width="16" height="14" rx="1.4" fill="#74f2b0" fillOpacity="0.52" stroke="#74f2b0" strokeWidth="1.6" />
      <path d="M4 12h16M12 5v14" stroke="#144d32" strokeWidth="1.1" />
    </>
  ),
  bboxTool: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="1" stroke="#ffe066" strokeDasharray="2.6 2" strokeWidth="1.6" />
      <rect x="8" y="8" width="8" height="8" fill="#4fa8f0" fillOpacity="0.9" stroke="#d6eeff" strokeWidth="1.1" />
    </>
  ),
  tomoAi: (
    <path d="M12 2.8l2 5.7 5.7 2-5.7 2-2 5.7-2-5.7-5.7-2 5.7-2z" fill="#ffe066" stroke="#fff3bf" strokeWidth="0.9" />
  ),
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
      viewBox="1 1 22 22" fill="none" stroke="currentColor"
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
