import type { Viewport3DProps } from "./Viewport3D";

interface ViewportGroupEditCueProps {
  isZh: boolean;
  editingGroupLabel: Viewport3DProps["editingGroupLabel"];
  onExitGroupEdit: Viewport3DProps["onExitGroupEdit"];
  onDoubleClickMesh: Viewport3DProps["onDoubleClickMesh"];
}

export function ViewportGroupEditCue({
  isZh,
  editingGroupLabel,
  onExitGroupEdit,
  onDoubleClickMesh,
}: ViewportGroupEditCueProps) {
  return (
    <>
      {/* Q-22B: group/block edit-mode pill */}
      {editingGroupLabel && (
        <div
          style={{
            position: "absolute",
            top: 10,
            left: "50%",
            transform: "translateX(-50%)",
            zIndex: 35,
            display: "flex",
            alignItems: "center",
            gap: 8,
            padding: "4px 6px 4px 12px",
            borderRadius: 999,
            background: "rgba(8, 15, 26, 0.78)",
            color: "#e2e8f0",
            fontSize: 12,
            whiteSpace: "nowrap",
            backdropFilter: "blur(6px)",
            WebkitBackdropFilter: "blur(6px)",
            boxShadow: "0 2px 12px rgba(0, 0, 0, 0.35)",
          }}
        >
          <span>
            {isZh
              ? `正在编辑 ${editingGroupLabel} — 双击空白处或按 Esc 退出`
              : `Editing ${editingGroupLabel} — Double-click empty space or press Esc to exit`}
          </span>
          <button
            type="button"
            onClick={() => {
              if (onExitGroupEdit) onExitGroupEdit();
              else onDoubleClickMesh?.(null);
            }}
            style={{
              border: "1px solid rgba(148, 163, 184, 0.5)",
              borderRadius: 999,
              background: "rgba(148, 163, 184, 0.18)",
              color: "#e2e8f0",
              fontSize: 11,
              padding: "2px 9px",
              cursor: "pointer",
            }}
          >
            {isZh ? "退出" : "Exit"}
          </button>
        </div>
      )}

    </>
  );
}
