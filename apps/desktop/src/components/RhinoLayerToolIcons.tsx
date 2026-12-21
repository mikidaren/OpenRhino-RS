import type { ReactNode } from "react";

export type RhinoLayerToolIconKind =
  | "newLayer"
  | "newSublayer"
  | "delete"
  | "moveUp"
  | "moveDown"
  | "filter"
  | "tools";

export type RhinoLayerRowIconKind = "search" | "bulb" | "lock" | "check" | "isolate";

const LAYER_TOOL_ART: Record<RhinoLayerToolIconKind, ReactNode> = {
  newLayer: (
    <>
      <polygon points="3,13.2 11.2,9.2 19.4,13.2 11.2,17.2" fill="#5da6e8" stroke="#b9deff" strokeWidth="0.7" strokeLinejoin="round" />
      <polygon points="3,9 11.2,5 19.4,9 11.2,13" fill="#e85d5d" stroke="#ffd0d0" strokeWidth="0.7" strokeLinejoin="round" />
      <circle cx="17.6" cy="17.4" r="4.6" fill="#28a845" stroke="#1f2329" strokeWidth="0.9" />
      <path d="M17.6 15.1v4.6M15.3 17.4h4.6" stroke="#ffffff" strokeWidth="1.9" strokeLinecap="round" />
    </>
  ),
  newSublayer: (
    <>
      <path d="M6.4 4.8v11.6h9.6" stroke="#cbd3df" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="6.4" cy="4.8" r="2.2" fill="#e85d5d" stroke="#ffd0d0" strokeWidth="0.6" />
      <circle cx="17.6" cy="16.4" r="4" fill="#4fa8f0" stroke="#c8e7ff" strokeWidth="0.8" />
      <circle cx="17.6" cy="16.4" r="1.4" fill="#ffffff" />
    </>
  ),
  delete: (
    <path d="M6 6l12 12M18 6L6 18" stroke="#f06565" strokeWidth="2.6" strokeLinecap="round" />
  ),
  moveUp: (
    <path d="M12 19V5.4M6.6 10.8 12 5.4l5.4 5.4" stroke="#eef2f8" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
  ),
  moveDown: (
    <path d="M12 5v13.6M6.6 13.2 12 18.6l5.4-5.4" stroke="#eef2f8" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
  ),
  filter: (
    <polygon
      points="4,5.4 20,5.4 14.2,12.6 14.2,19.2 9.8,17 9.8,12.6"
      fill="rgba(255, 209, 102, 0.22)"
      stroke="#ffd166"
      strokeWidth="1.9"
      strokeLinejoin="round"
    />
  ),
  tools: (
    <>
      <path
        d="M12 3.2l1.4 2.1 2.4-.6.5 2.4 2.3.8-.7 2.4 1.6 1.7-1.6 1.7.7 2.4-2.3.8-.5 2.4-2.4-.6L12 20.8l-1.4-2.1-2.4.6-.5-2.4-2.3-.8.7-2.4L4.5 12l1.6-1.7-.7-2.4 2.3-.8.5-2.4 2.4.6z"
        fill="rgba(158, 197, 255, 0.2)"
        stroke="#9ec5ff"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <circle cx="12" cy="12" r="3" fill="#252830" stroke="#9ec5ff" strokeWidth="1.7" />
    </>
  ),
};

/** Multi-tone +15% boosted Layer sub-toolbar icons matching the v3 mockup. */
export function RhinoLayerToolIcon({ kind, size = 18 }: { kind: RhinoLayerToolIconKind; size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="1.5 1.5 21 21"
      width={size}
      height={size}
      fill="none"
      aria-hidden="true"
      focusable="false"
      data-rhino-layer-tool-icon={kind}
    >
      {LAYER_TOOL_ART[kind]}
    </svg>
  );
}

/** Clean non-emoji SVG icons for the Layer panel search bar and table rows. */
export function RhinoLayerRowIcon({
  kind,
  active = true,
  size = 14,
}: {
  kind: RhinoLayerRowIconKind;
  active?: boolean;
  size?: number;
}) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      aria-hidden="true"
      focusable="false"
      data-rhino-layer-row-icon={kind}
      data-active={active ? "true" : "false"}
    >
      {kind === "search" && (
        <>
          <circle cx="10.8" cy="10.8" r="6.2" stroke="#8b98a9" strokeWidth="2.1" />
          <path d="M15.4 15.4 20.2 20.2" stroke="#8b98a9" strokeWidth="2.2" strokeLinecap="round" />
        </>
      )}
      {kind === "bulb" && (
        active ? (
          <>
            <path
              d="M12 3.2a6.2 6.2 0 0 0-3.9 11c.8.7 1.3 1.5 1.4 2.6h5c.1-1.1.6-1.9 1.4-2.6a6.2 6.2 0 0 0-3.9-11z"
              fill="#ffd43b"
              stroke="#fff3bf"
              strokeWidth="0.9"
              strokeLinejoin="round"
            />
            <path d="M10.2 8.6a2.3 2.3 0 0 1 2.9-.8" stroke="#fff9db" strokeWidth="1.2" strokeLinecap="round" />
            <rect x="9.1" y="17.5" width="5.8" height="2.8" rx="0.9" fill="#9aa4b2" />
            <line x1="10.2" y1="21.4" x2="13.8" y2="21.4" stroke="#cbd3df" strokeWidth="1.4" strokeLinecap="round" />
          </>
        ) : (
          <>
            <path
              d="M12 3.4a6 6 0 0 0-3.8 10.7c.8.6 1.2 1.4 1.3 2.5h5c.1-1.1.5-1.9 1.3-2.5A6 6 0 0 0 12 3.4z"
              stroke="#6f7b8c"
              strokeWidth="1.7"
              strokeLinejoin="round"
            />
            <path d="M9.4 18.8h5.2M10.4 21.4h3.2" stroke="#6f7b8c" strokeWidth="1.5" strokeLinecap="round" />
          </>
        )
      )}
      {kind === "lock" && (
        active ? (
          <>
            <path d="M7.6 11V7.8a4.4 4.4 0 0 1 8.8 0V11" stroke="#f0a44b" strokeWidth="2.1" strokeLinecap="round" />
            <rect x="5" y="10.8" width="14" height="10" rx="2" fill="#e29d4b" stroke="#ffd8a8" strokeWidth="0.8" />
            <circle cx="12" cy="15.8" r="1.5" fill="#252830" />
          </>
        ) : (
          <>
            <path d="M8.2 11V7.6a4.2 4.2 0 0 1 7.6-2.4" stroke="#8290a4" strokeWidth="1.9" strokeLinecap="round" />
            <rect x="5" y="10.8" width="14" height="10" rx="2" stroke="#8290a4" strokeWidth="1.7" />
            <circle cx="12" cy="15.8" r="1.2" fill="#8290a4" />
          </>
        )
      )}
      {kind === "check" && (
        <path d="M4.8 12.6 9.8 17.6l9.6-10.8" stroke="#7ee3a2" strokeWidth="2.8" strokeLinecap="round" strokeLinejoin="round" />
      )}
      {kind === "isolate" && (
        <>
          <circle cx="12" cy="12" r="7.6" stroke="#7fc1ff" strokeWidth="1.8" />
          <circle cx="12" cy="12" r="2.7" fill="#7fc1ff" />
        </>
      )}
    </svg>
  );
}
