import { FileUp } from "lucide-react";

interface ViewportDropOverlayProps {
  cadDragOver: boolean;
  isZh: boolean;
}

export function ViewportDropOverlay({
  cadDragOver,
  isZh,
}: ViewportDropOverlayProps) {
  return (
    <>
      {/* Q-10B: frosted drop-zone overlay while a CAD file hovers the viewport */}
      {cadDragOver && (
        <div
          aria-hidden="true"
          style={{
            position: "absolute",
            inset: 12,
            zIndex: 40,
            pointerEvents: "none",
            display: "grid",
            placeItems: "center",
            borderRadius: 16,
            border: "2px dashed rgba(125, 211, 252, 0.92)",
            background: "rgba(8, 15, 26, 0.38)",
            backdropFilter: "blur(6px) saturate(140%)",
            WebkitBackdropFilter: "blur(6px) saturate(140%)",
            boxShadow: "inset 0 0 0 1px rgba(255, 255, 255, 0.14), 0 18px 50px rgba(0, 0, 0, 0.35)",
          }}
        >
          <div
            style={{
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              gap: 8,
              color: "#e0f2fe",
              textAlign: "center",
              padding: 16,
            }}
          >
            <FileUp size={34} strokeWidth={1.75} />
            <div style={{ fontSize: 16, fontWeight: 700 }}>
              {isZh ? "拖放模型文件或图片底图" : "Drop models or reference images"}
            </div>
            <div style={{ fontSize: 12, opacity: 0.85 }}>
              OBJ · STL · PLY · DXF · DWG · SKP · STEP · IFC · glTF / GLB · 3DM · GH · SVG · OFF · JPG · PNG
            </div>
          </div>
        </div>
      )}
    </>
  );
}
