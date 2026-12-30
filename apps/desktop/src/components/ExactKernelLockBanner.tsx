import { useEffect, useState } from "react";

interface LockController {
  lockReason(): "quarantined" | "previewActive" | undefined;
  subscribeState(fn: () => void): () => void;
}

export function ExactKernelLockBanner({
  controller,
  zh,
  onNewDocument,
}: {
  controller: LockController | undefined;
  zh: boolean;
  onNewDocument: () => void;
}): JSX.Element | null {
  const [reason, setReason] = useState<"quarantined" | "previewActive" | undefined>(() =>
    controller?.lockReason(),
  );
  useEffect(() => {
    if (!controller) {
      setReason(undefined);
      return;
    }
    const sync = () => setReason(controller.lockReason());
    sync();
    return controller.subscribeState(sync);
  }, [controller]);

  if (!reason) return null;
  const overlayStyle = {
    position: "fixed" as const,
    top: 8,
    left: "50%",
    transform: "translateX(-50%)",
    zIndex: 1200,
    maxWidth: "calc(100vw - 32px)",
    borderRadius: 6,
    boxShadow: "0 6px 20px rgba(0, 0, 0, 0.45)",
    display: "flex",
    alignItems: "center",
    gap: 10,
    fontSize: 12,
  };
  if (reason === "previewActive") {
    return (
      <div
        role="status"
        data-testid="exact-preview-lock-banner"
        style={{
          ...overlayStyle,
          padding: "4px 10px",
          background: "#3b2f10",
          color: "#fde68a",
          border: "1px solid #92400e",
          pointerEvents: "none",
        }}
      >
        <span>
          {zh
            ? "当前有未结束的精确预览租约，写入与操作轴拖动暂时暂停；请完成或按 Esc 取消当前操作。"
            : "An active exact preview lease is open; edits and Gumball drags are paused until you confirm or press Esc."}
        </span>
      </div>
    );
  }
  return (
    <div
      role="alert"
      data-testid="exact-quarantine-banner"
      style={{
        ...overlayStyle,
        padding: "6px 12px",
        gap: 12,
        background: "#451214",
        color: "#fecaca",
        border: "1px solid #dc2626",
      }}
    >
      <span style={{ flex: 1 }}>
        {zh
          ? "精确建模内核已进入隔离保护状态（上次内核回执无法确认），操作轴与写入操作已暂停。请保存可导出的视图后新建或重新打开文档以恢复。"
          : "The exact modeling kernel entered quarantine (the last kernel receipt could not be verified). Gumball drags and edits are paused. Create a new document or reopen the project to resume."}
      </span>
      <button
        type="button"
        onClick={onNewDocument}
        style={{
          padding: "2px 8px",
          fontSize: 12,
          background: "#7f1d1d",
          color: "#fff",
          border: "1px solid #f87171",
          borderRadius: 4,
          cursor: "pointer",
          whiteSpace: "nowrap",
        }}
      >
        {zh ? "新建恢复" : "New Document"}
      </button>
    </div>
  );
}
