import type { InteractiveSessionState } from "../types/blueprint";
import type { InteractionProfile } from "./interactionProfile";

export const SKETCHUP_COPY_TOGGLE_COMMANDS = new Set([
  "Move",
  "Rotate",
  "Rotate3D",
  "Scale",
  "Scale1D",
  "Scale2D",
  "Mirror",
]);

export function canToggleSketchCopy(
  session: Pick<InteractiveSessionState, "commandName" | "options"> | null | undefined,
): boolean {
  return !!session && SKETCHUP_COPY_TOGGLE_COMMANDS.has(session.commandName) && session.options.__selecting !== "Yes";
}

function isEditableElement(el: Element | null | undefined): boolean {
  if (!el || typeof (el as HTMLElement).tagName !== "string") return false;
  const tag = (el as HTMLElement).tagName.toUpperCase();
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || (el as HTMLElement).isContentEditable === true;
}

function hasOpenModal(doc: Document | undefined): boolean {
  return !!doc?.querySelector('dialog[open], [aria-modal="true"]:not([hidden])');
}

export function installSketchCopyToggle(ports: {
  profile(): InteractionProfile;
  session(): Pick<InteractiveSessionState, "commandName" | "options"> | null;
  onToggle(): void;
  macOS?: boolean;
  win?: Window;
  doc?: Document;
}): () => void {
  const win = ports.win ?? (typeof window !== "undefined" ? window : undefined);
  const doc = ports.doc ?? (typeof document !== "undefined" ? document : undefined);
  if (!win || !doc) return () => {};

  const macOS = ports.macOS ?? (typeof navigator !== "undefined" && /^Mac/i.test(navigator.platform));
  const triggerKey = macOS ? "Alt" : "Control";
  let armed = false;

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === triggerKey) {
      if (e.repeat) return;
      const otherModifier = macOS ? (e.ctrlKey || e.metaKey || e.shiftKey) : (e.altKey || e.metaKey || e.shiftKey);
      if (
        ports.profile() !== "sketchup" ||
        !canToggleSketchCopy(ports.session()) ||
        otherModifier ||
        isEditableElement(doc.activeElement) ||
        hasOpenModal(doc)
      ) {
        armed = false;
        return;
      }
      armed = true;
      return;
    }
    armed = false;
  };

  const onPointerDown = () => {
    armed = false;
  };

  const onBlur = () => {
    armed = false;
  };

  const onKeyUp = (e: KeyboardEvent) => {
    if (e.key !== triggerKey || !armed) return;
    armed = false;
    if (ports.profile() !== "sketchup" || !canToggleSketchCopy(ports.session()) || hasOpenModal(doc)) return;
    e.preventDefault();
    ports.onToggle();
  };

  win.addEventListener("keydown", onKeyDown);
  win.addEventListener("keyup", onKeyUp);
  win.addEventListener("blur", onBlur);
  doc.addEventListener("pointerdown", onPointerDown, true);

  return () => {
    win.removeEventListener("keydown", onKeyDown);
    win.removeEventListener("keyup", onKeyUp);
    win.removeEventListener("blur", onBlur);
    doc.removeEventListener("pointerdown", onPointerDown, true);
  };
}
