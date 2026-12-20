/** OrbitControls may miss the last pointerup while focus is away. One cancelled
 * touch must not terminate a multi-touch orbit: recover only on window blur/hide. */
export function listenViewportFocusLoss(windowTarget: EventTarget,
  documentTarget: EventTarget & { readonly visibilityState: DocumentVisibilityState },
  cancelInteraction: () => void, orbiting: { current: boolean },
  settleLod: () => void, invalidate: () => void) {
  const end = () => {
    cancelInteraction();
    if (!orbiting.current) return;
    orbiting.current = false;
    settleLod();
  };
  const visibilityChanged = () => {
    invalidate();
    if (documentTarget.visibilityState === "hidden") end();
  };
  windowTarget.addEventListener("blur", end);
  documentTarget.addEventListener("visibilitychange", visibilityChanged);
  return () => {
    windowTarget.removeEventListener("blur", end);
    documentTarget.removeEventListener("visibilitychange", visibilityChanged);
  };
}
