import type { ReactNode } from "react";
import type { RhinoRightPanelId } from "./rhinoRightPanelRegistry";

export interface RhinoPanelIconProps {
  id: RhinoRightPanelId;
  size?: number;
  className?: string;
}

/** Distinct, multi-tone Rhino 9 SVG diagrams matching the approved v3 mockup.
 *  Every registered panel ID (31 native + 3 TOMO3D extensions) has its own
 *  bespoke icon inside a 24×24 viewBox — zero generic fallback. */
const PANEL_ART: Record<RhinoRightPanelId, ReactNode> = {
  // ── 6 Primary Right-Rail Icons (v3 approved) ───────────────────────────
  Properties: (
    <>
      <circle cx="12" cy="12" r="8" stroke="#1b1c20" strokeWidth="4.6" />
      <path d="M12 4a8 8 0 0 1 8 8" stroke="#ffd43b" strokeWidth="3.5" strokeLinecap="butt" />
      <path d="M20 12a8 8 0 0 1-8 8" stroke="#51cf66" strokeWidth="3.5" strokeLinecap="butt" />
      <path d="M12 20a8 8 0 0 1-8-8" stroke="#339af0" strokeWidth="3.5" strokeLinecap="butt" />
      <path d="M4 12a8 8 0 0 1 8-8" stroke="#f06595" strokeWidth="3.5" strokeLinecap="butt" />
      <circle cx="12" cy="12" r="4.8" stroke="#1b1c20" strokeWidth="1" fill="#23262e" />
      <circle cx="12" cy="12" r="1.7" fill="#eef3fa" />
    </>
  ),
  Layers: (
    <>
      <polygon points="3,15.5 12,11 21,15.5 12,20" fill="#5da6e8" stroke="#b9deff" strokeWidth="0.7" strokeLinejoin="round" />
      <polygon points="3,11.5 12,7 21,11.5 12,16" fill="#51cf66" stroke="#c3f5cf" strokeWidth="0.7" strokeLinejoin="round" />
      <polygon points="3,7.5 12,3 21,7.5 12,12" fill="#e85d5d" stroke="#ffd0d0" strokeWidth="0.7" strokeLinejoin="round" />
    </>
  ),
  Materials: (
    <g transform="rotate(-35 12 12)">
      <rect x="2.5" y="9" width="2.4" height="6" rx="0.6" fill="#9aa8bc" />
      <rect x="4.8" y="8" width="12.2" height="8" rx="1.6" fill="#e6edf7" stroke="#9aa8bc" strokeWidth="0.6" />
      <rect x="7.8" y="8" width="5.2" height="8" fill="#e86f2d" />
      <rect x="7.8" y="8" width="5.2" height="2.2" fill="#ff9d5c" />
      <path d="M17 9.8h2.6a.9.9 0 0 1 .9.9v2.6a.9.9 0 0 1-.9.9H17z" fill="#cdd7e6" />
      <rect x="19.6" y="10.4" width="2" height="3.2" rx="0.6" fill="#ffffff" />
    </g>
  ),
  Sun: (
    <>
      <g stroke="#ffd43b" strokeWidth="1.9" strokeLinecap="round">
        <line x1="12" y1="2.2" x2="12" y2="5.1" />
        <line x1="12" y1="18.9" x2="12" y2="21.8" />
        <line x1="2.2" y1="12" x2="5.1" y2="12" />
        <line x1="18.9" y1="12" x2="21.8" y2="12" />
        <line x1="5.1" y1="5.1" x2="7.2" y2="7.2" />
        <line x1="16.8" y1="16.8" x2="18.9" y2="18.9" />
        <line x1="18.9" y1="5.1" x2="16.8" y2="7.2" />
        <line x1="7.2" y1="16.8" x2="5.1" y2="18.9" />
      </g>
      <circle cx="12" cy="12" r="5.6" fill="#ff922b" stroke="#ffd43b" strokeWidth="0.9" />
      <circle cx="11" cy="10.8" r="2.6" fill="#ffc078" opacity="0.7" />
    </>
  ),
  BoxEdit: (
    <>
      <polygon points="12,3.4 20.4,7.6 20.4,16.4 12,20.6 3.6,16.4 3.6,7.6" fill="#2b5d34" stroke="#7ee3a2" strokeWidth="1.3" strokeLinejoin="round" />
      <polygon points="12,3.4 20.4,7.6 12,11.8 3.6,7.6" fill="#3e854b" />
      <path d="M3.6 7.6 12 11.8l8.4-4.2M12 11.8v8.8" stroke="#7ee3a2" strokeWidth="1.15" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="12" cy="3.4" r="1.55" fill="#ffffff" />
      <circle cx="20.4" cy="7.6" r="1.55" fill="#ffffff" />
      <circle cx="3.6" cy="7.6" r="1.55" fill="#ffffff" />
      <circle cx="12" cy="11.8" r="1.55" fill="#ffffff" />
      <circle cx="20.4" cy="16.4" r="1.4" fill="#d9ffe7" />
      <circle cx="3.6" cy="16.4" r="1.4" fill="#d9ffe7" />
    </>
  ),
  Help: (
    <>
      <rect x="2.6" y="2.6" width="18.8" height="18.8" rx="4.4" fill="#3a7bd5" stroke="#69a7f5" strokeWidth="0.9" />
      <path d="M8.8 9.2a3.3 3.3 0 1 1 4.6 3c-1 .45-1.4 1.05-1.4 2.1" stroke="#ffffff" strokeWidth="2.35" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="12" cy="17.5" r="1.35" fill="#ffffff" />
    </>
  ),

  // ── 25 Additional Rhino Native Panels ──────────────────────────────────
  Lights: (
    <>
      <g stroke="#ffe066" strokeWidth="1.3" strokeLinecap="round">
        <line x1="12" y1="1.8" x2="12" y2="3.5" />
        <line x1="4.6" y1="5.2" x2="6" y2="6.4" />
        <line x1="19.4" y1="5.2" x2="18" y2="6.4" />
        <line x1="3.4" y1="10.4" x2="5.1" y2="10.4" />
        <line x1="20.6" y1="10.4" x2="18.9" y2="10.4" />
      </g>
      <path d="M12 4.8a5.4 5.4 0 0 0-3.4 9.6c.7.6 1.1 1.4 1.2 2.3h4.4c.1-.9.5-1.7 1.2-2.3A5.4 5.4 0 0 0 12 4.8z" fill="#ffd43b" stroke="#fff3bf" strokeWidth="0.8" />
      <path d="M10.4 9.6c.4-.9 1.6-1.4 2.6-.9" stroke="#fff9db" strokeWidth="1.1" strokeLinecap="round" />
      <rect x="9.3" y="17.2" width="5.4" height="3.2" rx="1" fill="#9aa4b2" />
      <path d="M10.2 21.3h3.6" stroke="#cbd3df" strokeWidth="1.3" strokeLinecap="round" />
    </>
  ),
  LayerStateManager: (
    <>
      <polygon points="2.5,15.5 9.8,11.8 17,15.5 9.8,19.2" fill="#5da6e8" stroke="#b9deff" strokeWidth="0.6" />
      <polygon points="2.5,11.8 9.8,8.1 17,11.8 9.8,15.5" fill="#51cf66" stroke="#c3f5cf" strokeWidth="0.6" />
      <polygon points="2.5,8.1 9.8,4.4 17,8.1 9.8,11.8" fill="#e85d5d" stroke="#ffd0d0" strokeWidth="0.6" />
      <path d="M14.8 11.2h6.4v10l-3.2-2.1-3.2 2.1z" fill="#ffd166" stroke="#fff3bf" strokeWidth="0.8" strokeLinejoin="round" />
    </>
  ),
  Notes: (
    <>
      <path d="M4.5 3.4h11l4 4v13.2a1 1 0 0 1-1 1h-14a1 1 0 0 1-1-1V4.4a1 1 0 0 1 1-1z" fill="#f5dd90" stroke="#e6c35a" strokeWidth="0.8" />
      <path d="M15.5 3.4v4h4z" fill="#d9b95b" />
      <path d="M7 10.6h9M7 13.8h7.5M7 17h5" stroke="#4c5666" strokeWidth="1.35" strokeLinecap="round" />
      <path d="M13.5 18.8l5.8-5.8 1.8 1.8-5.8 5.8-2.3.5z" fill="#5da6e8" stroke="#d0ebff" strokeWidth="0.6" strokeLinejoin="round" />
    </>
  ),
  DraftAngle: (
    <>
      <line x1="12" y1="2.3" x2="12" y2="21.7" stroke="#9aa8bc" strokeWidth="1" strokeDasharray="2 1.8" />
      <polygon points="8.6,5.2 15.4,5.2 16.8,10.2 7.2,10.2" fill="#51cf66" />
      <polygon points="7.2,10.2 16.8,10.2 18.2,15 5.8,15" fill="#ffd43b" />
      <polygon points="5.8,15 18.2,15 19.6,19.4 4.4,19.4" fill="#f06565" />
      <path d="M8.6 5.2h6.8l4.2 14.2H4.4z" stroke="#e6edf7" strokeWidth="0.9" strokeLinejoin="round" />
      <path d="M12 2.4l-2 2.1h4z" fill="#eef3fa" />
    </>
  ),
  Zebra: (
    <>
      <path d="M3.2 16.8C4 8.2 9.2 3.8 15.4 3.8c3.6 0 5.4 2.4 5.4 5.4 0 6.6-5.2 11-12.2 11-2.8 0-4.9-1.2-5.4-3.4z" fill="#e6edf7" stroke="#9aa8bc" strokeWidth="0.9" />
      <path d="M6.4 17.8C7.8 11.4 11.2 7.2 16.6 5.1" stroke="#1c222b" strokeWidth="2.1" strokeLinecap="round" />
      <path d="M10.4 19.5c2.2-5 5.1-8.2 9.2-10.2" stroke="#1c222b" strokeWidth="2.1" strokeLinecap="round" />
      <path d="M4.2 13.6C5.6 9.4 8 6.4 11.5 4.6" stroke="#1c222b" strokeWidth="1.8" strokeLinecap="round" />
    </>
  ),
  EdgeAnalysis: (
    <>
      <polygon points="12,3.5 20.2,7.6 20.2,16.4 12,20.5 3.8,16.4 3.8,7.6" fill="#2c5f8a" fillOpacity="0.85" stroke="#4fa8f0" strokeWidth="1.2" strokeLinejoin="round" />
      <path d="M3.8 7.6 12 11.8l8.2-4.2M12 11.8v8.7" stroke="#8ecbff" strokeWidth="1" />
      <path d="M12 3.5 20.2 7.6M12 11.8v8.7" stroke="#ff4fa3" strokeWidth="2.2" strokeLinecap="round" />
      <circle cx="12" cy="11.8" r="1.4" fill="#ffd166" />
      <circle cx="20.2" cy="7.6" r="1.4" fill="#ffd166" />
    </>
  ),
  EdgeContinuity: (
    <>
      <path d="M2.8 17.2C6 15.8 9 13.8 12 12" stroke="#5da6e8" strokeWidth="2.2" strokeLinecap="round" />
      <path d="M12 12c3-1.8 6-3.8 9.2-5.2" stroke="#51cf66" strokeWidth="2.2" strokeLinecap="round" />
      <path d="M5.4 11.2 6.8 15M8.4 8.6 9.5 13.4M14.4 6 14.9 10.2M17.5 4.2l.8 4.4" stroke="#ffd166" strokeWidth="1.4" strokeLinecap="round" />
      <path d="M5.4 11.2c2.2-2.6 5.6-4.4 12.1-7" stroke="#ffd166" strokeWidth="1" strokeDasharray="1.8 1.6" />
      <circle cx="12" cy="12" r="2.1" fill="#eef3fa" stroke="#1b1c20" strokeWidth="0.8" />
    </>
  ),
  Mark: (
    <>
      <path d="M5.2 19.6 9.2 15.6" stroke="#b9c6d8" strokeWidth="1.7" strokeLinecap="round" />
      <circle cx="4.8" cy="19.6" r="1.6" fill="#ffd166" />
      <path d="M13.2 4.2a6.4 6.4 0 1 1-4.5 10.9l-1.5 1.5v-3.7A6.4 6.4 0 0 1 13.2 4.2z" fill="#ffd166" stroke="#fff3bf" strokeWidth="0.8" strokeLinejoin="round" />
      <circle cx="13.2" cy="10.6" r="2.3" fill="#e85d5d" />
    </>
  ),
  GroundPlane: (
    <>
      <ellipse cx="12" cy="14.2" rx="4.2" ry="1.6" fill="#0d1117" opacity="0.55" />
      <polygon points="2.6,17.2 7.2,10.2 16.8,10.2 21.4,17.2" fill="#4fa8f0" fillOpacity="0.34" stroke="#7fc1ff" strokeWidth="1.2" strokeLinejoin="round" />
      <path d="M5 13.6h14M12 10.2v7M8.2 17.2l2.1-7M15.8 17.2l-2.1-7" stroke="#7fa2c9" strokeWidth="0.9" />
      <rect x="9.6" y="4.5" width="4.8" height="7" rx="0.8" fill="#e6edf7" stroke="#9aa8bc" strokeWidth="0.8" />
    </>
  ),
  PointDeviation: (
    <>
      <path d="M2.8 15.8C7.5 10.2 15 11.4 21.2 15.4" stroke="#5da6e8" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="6.4" y1="8.2" x2="6.4" y2="12.8" stroke="#51cf66" strokeWidth="1.4" />
      <line x1="12" y1="5" x2="12" y2="11.8" stroke="#f06565" strokeWidth="1.5" />
      <line x1="17.6" y1="8.8" x2="17.6" y2="13.2" stroke="#ffd166" strokeWidth="1.4" />
      <circle cx="6.4" cy="8.2" r="1.7" fill="#51cf66" />
      <circle cx="12" cy="5" r="1.9" fill="#f06565" />
      <circle cx="17.6" cy="8.8" r="1.7" fill="#ffd166" />
      <path d="M3.2 19.6h17.6" stroke="#7d92ab" strokeWidth="1" strokeDasharray="2 2" />
    </>
  ),
  Direction: (
    <>
      <path d="M3.2 16.4q6.8-4.2 17.6 0l-2.8 4.4q-8.4-2.8-12 0z" fill="#4fa8f0" fillOpacity="0.55" stroke="#9cd0ff" strokeWidth="1.1" strokeLinejoin="round" />
      <path d="M12 15.6V4.4M9.4 7l2.6-2.8L14.6 7" stroke="#ffffff" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M12 15.6h6.4M16.8 13.8l1.9 1.8-1.9 1.8" stroke="#f06565" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M12 15.6l-5.2 2.4M8.7 15.8l-2.2 2.4 3.2.2" stroke="#51cf66" strokeWidth="1.35" strokeLinecap="round" strokeLinejoin="round" />
    </>
  ),
  Worksession: (
    <>
      <rect x="2.8" y="4.2" width="10.4" height="12.6" rx="1.4" fill="#3a7bd5" fillOpacity="0.85" stroke="#a5d8ff" strokeWidth="1" />
      <rect x="10.8" y="7.2" width="10.4" height="12.6" rx="1.4" fill="#6b7788" fillOpacity="0.9" stroke="#cbd3df" strokeWidth="1" />
      <path d="M6 8.2h4M6 11h3" stroke="#e6edf7" strokeWidth="1.2" strokeLinecap="round" />
      <path d="M14 11.4h4M14 14.2h4" stroke="#eef3fa" strokeWidth="1.2" strokeLinecap="round" />
      <path d="M8.6 14.2h6.8" stroke="#7ee3a2" strokeWidth="2.1" strokeLinecap="round" />
      <circle cx="8.6" cy="14.2" r="1.4" fill="#7ee3a2" />
      <circle cx="15.4" cy="14.2" r="1.4" fill="#7ee3a2" />
    </>
  ),
  Thickness: (
    <>
      <path d="M3.2 14.6C6.4 6.6 17.6 6.6 20.8 14.6" stroke="#5da6e8" strokeWidth="2.4" strokeLinecap="round" />
      <path d="M6 17.8c2.2-5 9.8-5 12 0" stroke="#2cc7c7" strokeWidth="2.2" strokeLinecap="round" />
      <path d="M12 8.2v6M9.8 10.2 12 8l2.2 2.2M9.8 12.6 12 14.8l2.2-2.2" stroke="#ffd166" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </>
  ),
  Environments: (
    <>
      <clipPath id="tomo-env-clip"><circle cx="12" cy="12" r="8.8" /></clipPath>
      <circle cx="12" cy="12" r="8.8" fill="#4fa8f0" stroke="#b9deff" strokeWidth="1" />
      <g clipPath="url(#tomo-env-clip)">
        <rect x="2.5" y="13.5" width="19" height="8.5" fill="#4a5568" />
        <ellipse cx="12" cy="13.5" rx="7.5" ry="2.2" fill="#ffd166" opacity="0.85" />
        <circle cx="12" cy="11.2" r="3" fill="#ffe066" />
      </g>
      <circle cx="12" cy="12" r="8.8" stroke="#9ec5ff" strokeWidth="1" />
    </>
  ),
  EnvironmentMap: (
    <>
      <circle cx="12" cy="12" r="8.6" fill="#2c537e" stroke="#9ec5ff" strokeWidth="1.1" />
      <path d="M4.2 11.4c3.4-2.2 12.2-2.2 15.6 0v3.2c-3.4 1.8-12.2 1.8-15.6 0z" fill="#a5d8ff" opacity="0.72" />
      <path d="M6.4 8.2c2.2-2 5.4-2.5 8.2-1.8" stroke="#ffffff" strokeWidth="1.8" strokeLinecap="round" />
      <circle cx="8.8" cy="7.6" r="1.4" fill="#ffffff" />
    </>
  ),
  Calculator: (
    <>
      <rect x="4.5" y="2.8" width="15" height="18.4" rx="2.4" fill="#3b4252" stroke="#8592a6" strokeWidth="1" />
      <rect x="6.8" y="5.2" width="10.4" height="4.2" rx="1" fill="#69a7f5" />
      <rect x="6.9" y="11.2" width="2.4" height="2.2" rx="0.5" fill="#eef2f8" />
      <rect x="10.8" y="11.2" width="2.4" height="2.2" rx="0.5" fill="#eef2f8" />
      <rect x="14.7" y="11.2" width="2.4" height="2.2" rx="0.5" fill="#eef2f8" />
      <rect x="6.9" y="14.6" width="2.4" height="2.2" rx="0.5" fill="#eef2f8" />
      <rect x="10.8" y="14.6" width="2.4" height="2.2" rx="0.5" fill="#eef2f8" />
      <rect x="6.9" y="17.8" width="6.3" height="1.8" rx="0.5" fill="#cbd3df" />
      <rect x="14.7" y="14.6" width="2.4" height="5" rx="0.6" fill="#ff922b" />
    </>
  ),
  Tutorials: (
    <>
      <path d="M3 6.2c3.2-1 6.2-.7 9 1.2v12.2c-2.8-1.5-5.8-1.8-9-1z" fill="#e6edf7" stroke="#3a7bd5" strokeWidth="1.1" strokeLinejoin="round" />
      <path d="M21 6.2c-3.2-1-6.2-.7-9 1.2v12.2c2.8-1.5 5.8-1.8 9-1z" fill="#d3e2f5" stroke="#3a7bd5" strokeWidth="1.1" strokeLinejoin="round" />
      <circle cx="16.4" cy="14.8" r="4.4" fill="#51cf66" stroke="#1b1c20" strokeWidth="0.9" />
      <polygon points="15.3,12.8 18.6,14.8 15.3,16.8" fill="#ffffff" />
    </>
  ),
  MacroEditor: (
    <>
      <rect x="2.8" y="3.8" width="18.4" height="16.4" rx="2.4" fill="#252a34" stroke="#6c7a91" strokeWidth="1" />
      <path d="M2.8 6.2a2.4 2.4 0 0 1 2.4-2.4h13.6a2.4 2.4 0 0 1 2.4 2.4v2H2.8z" fill="#4fa8f0" />
      <path d="M6.4 11.4 9.2 13.6l-2.8 2.2" stroke="#7ee3a2" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <line x1="11.2" y1="15.8" x2="17.2" y2="15.8" stroke="#ffd166" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="12.2" y1="12" x2="17.2" y2="12" stroke="#cbd3df" strokeWidth="1.3" strokeLinecap="round" />
    </>
  ),
  Libraries: (
    <>
      <rect x="3.5" y="4.2" width="4.8" height="14.4" rx="0.9" fill="#5da6e8" stroke="#bfe0ff" strokeWidth="0.7" />
      <rect x="9.6" y="6.2" width="4.8" height="12.4" rx="0.9" fill="#e86f2d" stroke="#ffd0b5" strokeWidth="0.7" />
      <rect x="15.7" y="4.8" width="4.8" height="13.8" rx="0.9" fill="#51cf66" stroke="#c3f5cf" strokeWidth="0.7" />
      <rect x="2.4" y="18.6" width="19.2" height="2" rx="0.8" fill="#cbd3df" />
      <line x1="4.7" y1="7.4" x2="7.1" y2="7.4" stroke="#ffffff" strokeWidth="1.1" />
      <line x1="10.8" y1="9.4" x2="13.2" y2="9.4" stroke="#ffffff" strokeWidth="1.1" />
      <line x1="16.9" y1="8" x2="19.3" y2="8" stroke="#ffffff" strokeWidth="1.1" />
    </>
  ),
  Snapshots: (
    <>
      <path d="M3.2 8.2h3.4l1.5-2.2h6.8l1.5 2.2h4.4a1.4 1.4 0 0 1 1.4 1.4v8.6a1.4 1.4 0 0 1-1.4 1.4H3.2a1.4 1.4 0 0 1-1.4-1.4V9.6a1.4 1.4 0 0 1 1.4-1.4z" fill="#cbd3df" stroke="#8592a6" strokeWidth="0.8" />
      <circle cx="11.8" cy="13.6" r="4" fill="#3a7bd5" stroke="#1f2937" strokeWidth="1.2" />
      <circle cx="10.7" cy="12.5" r="1.1" fill="#d0ebff" />
      <path d="M18.6 3.2v4M16.6 5.2h4" stroke="#ffd166" strokeWidth="1.7" strokeLinecap="round" />
    </>
  ),
  CurvatureAnalysis: (
    <>
      <path d="M2.8 14.5C5.5 6.8 11.2 4.8 16.2 7.2c2.2 1.1 3.8 2.4 5 4.2l-3.4 6.8c-4.2-2.4-9.8-2.2-15-.2z" fill="#51cf66" stroke="#e6edf7" strokeWidth="0.9" strokeLinejoin="round" />
      <path d="M2.8 14.5C4.5 9.6 7.4 6.9 10.6 6.2l1.6 10.8c-3.4-.2-6.6.1-9.4 1z" fill="#339af0" opacity="0.9" />
      <path d="M13.2 6.2c3.2.5 5.8 2.1 8 5.2l-3.4 6.8c-1.8-1-3.6-1.5-5.6-1.7z" fill="#f06565" opacity="0.88" />
      <path d="M10.2 6.3c1.6-.2 2.9-.1 4.2.2l-1 10.7c-1.2-.1-2.2-.2-3.4-.2z" fill="#ffd43b" opacity="0.9" />
    </>
  ),
  CurvatureGraph: (
    <>
      <path d="M4.6 16.5L5 9.8M8 12.8L6.6 4.8M12 11.6V3.2M16 12.6l1.5-7.4M19.4 16l.8-6" stroke="#ff7b72" strokeWidth="1.2" strokeLinecap="round" />
      <path d="M4.8 9.8C7.6 3.8 16.4 3.4 20.2 10" stroke="#ffd166" strokeWidth="1.2" strokeDasharray="1.8 1.5" />
      <path d="M2.8 18.8C6.6 9.8 17.4 9.8 21.2 18.8" stroke="#eef3fa" strokeWidth="2.1" strokeLinecap="round" />
    </>
  ),
  SoftTransform: (
    <>
      <ellipse cx="12" cy="17.2" rx="8.6" ry="3" fill="#ff922b" opacity="0.32" />
      <path d="M3 17.5C6.8 17.5 8 9.2 12 9.2s5.2 8.3 9 8.3" fill="#a855f7" fillOpacity="0.45" stroke="#c084fc" strokeWidth="1.7" strokeLinecap="round" />
      <path d="M12 9.4V3.4M9.6 5.8 12 3.3l2.4 2.5" stroke="#7ee3a2" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="12" cy="9.4" r="1.7" fill="#ffd166" />
    </>
  ),
  Textures: (
    <>
      <rect x="3.4" y="3.4" width="17.2" height="17.2" rx="2" fill="#2c3544" stroke="#8592a6" strokeWidth="1" />
      <rect x="3.8" y="3.8" width="5.5" height="5.5" fill="#eef2f8" />
      <rect x="14.7" y="3.8" width="5.5" height="5.5" fill="#4fa8f0" />
      <rect x="9.25" y="9.25" width="5.5" height="5.5" fill="#eef2f8" />
      <rect x="3.8" y="14.7" width="5.5" height="5.5" fill="#4fa8f0" />
      <rect x="14.7" y="14.7" width="5.5" height="5.5" fill="#eef2f8" />
      <circle cx="17.5" cy="6.5" r="1.3" fill="#ffd166" />
    </>
  ),
  Notifications: (
    <>
      <path d="M12 4.2a5.2 5.2 0 0 0-5.2 5.2v3.8L4.8 16v1.2h14.4V16l-2-2.8V9.4A5.2 5.2 0 0 0 12 4.2z" fill="#ffd166" stroke="#fff3bf" strokeWidth="0.9" strokeLinejoin="round" />
      <path d="M9.8 18.4a2.3 2.3 0 0 0 4.4 0" fill="#e6a700" />
      <circle cx="17.5" cy="6.4" r="3.4" fill="#3a7bd5" stroke="#1b1c20" strokeWidth="1" />
    </>
  ),

  // ── 3 TOMO3D Extension Panels (v3 approved) ────────────────────────────
  TomoAI: (<g stroke="#86baff" strokeWidth="1.5" fill="none"><path d="M3 4h18v12H9l-5 4v-4H3z"/><path d="M12 6v8M8 10h8"/><circle cx="12" cy="10" r="3" fill="#86baff" stroke="none"/></g>),
  BlueprintParameters: (
    <>
      <rect x="2.6" y="2.6" width="18.8" height="18.8" rx="4.6" fill="#2ea043" stroke="#7ee3a2" strokeWidth="0.9" />
      <path d="M8.6 8.2C11.4 8.2 12.6 15.6 15.4 15.6" stroke="#ffffff" strokeWidth="1.5" strokeLinecap="round" />
      <path d="M8.6 15.6C11.6 15.6 12.4 8.2 15.4 8.2" stroke="#d3f9d8" strokeWidth="1.2" strokeLinecap="round" opacity="0.8" />
      <circle cx="7.4" cy="8.2" r="2.1" fill="#ffffff" />
      <circle cx="7.4" cy="15.6" r="2.1" fill="#ffffff" />
      <circle cx="16.6" cy="8.2" r="2.1" fill="#ffd43b" />
      <circle cx="16.6" cy="15.6" r="2.1" fill="#ffd43b" />
    </>
  ),
  QuantityTakeoff: (
    <>
      <rect x="3.8" y="11.4" width="4.4" height="8" rx="0.9" fill="#4fa8f0" stroke="#b9deff" strokeWidth="0.6" />
      <rect x="9.8" y="6.8" width="4.4" height="12.6" rx="0.9" fill="#51cf66" stroke="#c3f5cf" strokeWidth="0.6" />
      <rect x="15.8" y="3.8" width="4.4" height="15.6" rx="0.9" fill="#ffd166" stroke="#fff3bf" strokeWidth="0.6" />
      <line x1="2.6" y1="20.2" x2="21.4" y2="20.2" stroke="#cbd3df" strokeWidth="1.5" strokeLinecap="round" />
    </>
  ),
  PluginExtensions: (
    <>
      <path d="M4.2 8.2a1.4 1.4 0 0 1 1.4-1.4h3a2 2 0 1 1 3.8 0h2.8a1.4 1.4 0 0 1 1.4 1.4v3a2 2 0 1 1 0 3.8v3a1.4 1.4 0 0 1-1.4 1.4H5.6a1.4 1.4 0 0 1-1.4-1.4z" fill="#2cc7c7" fillOpacity="0.9" stroke="#a8ffff" strokeWidth="0.9" strokeLinejoin="round" />
      <circle cx="10.5" cy="13.2" r="3" fill="#b967d6" stroke="#f0d6fb" strokeWidth="0.8" />
      <circle cx="10.5" cy="13.2" r="1.2" fill="#ffd166" />
    </>
  ),
  TomoAsset: <g stroke="#253342" strokeWidth="1.4"><path fill="#ffca75" d="M2 7 12 2 22 7 12 12Z"/><path fill="#48b6aa" d="M2 7 12 12V22L2 17Z"/><path fill="#3993d3" d="M22 7 12 12V22L22 17Z"/></g>,
  KineticTimeline: (
    <>
      <rect x="2.6" y="4.2" width="18.8" height="15.6" rx="3" fill="#252c38" stroke="#6c7f99" strokeWidth="1" />
      <line x1="5.2" y1="15.2" x2="18.8" y2="15.2" stroke="#5c728d" strokeWidth="1.6" strokeLinecap="round" />
      <line x1="5.2" y1="15.2" x2="12.8" y2="15.2" stroke="#2cc7c7" strokeWidth="1.8" strokeLinecap="round" />
      <polygon points="8.6,13.1 10.6,15.2 8.6,17.3 6.6,15.2" fill="#ffd43b" />
      <polygon points="15.8,13.1 17.8,15.2 15.8,17.3 13.8,15.2" fill="#ff6b6b" />
      <polygon points="9.6,6.8 16.2,9.8 9.6,12.8" fill="#ff6b6b" stroke="#ffd8d8" strokeWidth="0.7" strokeLinejoin="round" />
    </>
  ),
};

export const RHINO_PANEL_ICON_IDS = Object.keys(PANEL_ART) as RhinoRightPanelId[];

export function RhinoPanelIcon({ id, size = 22, className }: RhinoPanelIconProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="1.2 1.2 21.6 21.6"
      width={size}
      height={size}
      fill="none"
      aria-hidden="true"
      focusable="false"
      data-rhino-panel-icon={id}
      className={className}
    >
      {PANEL_ART[id]}
    </svg>
  );
}
