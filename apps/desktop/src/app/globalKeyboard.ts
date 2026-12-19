import type { InteractiveSessionState } from "../types/blueprint";
import { commandPhysicalText,isCommandImeKey } from "../rhino/commandPhysicalKeys";
import { isSketchViewportTool,sketchKey } from "../viewport/sketchKeys";
import type { InteractionProfile } from "../viewport/interactionProfile";
import { isPlatformFunctionKey } from "./platformKeys";
import type { KeyboardActions,LayoutMode } from "./types";

type Current<T> = Readonly<{current:T}>;
type ClipboardPointerOwner = {pane:HTMLElement;session:object;active:Element|null};
type SketchSession = Pick<InteractiveSessionState,"commandName"|"componentTransform"|"facePlane"|"sketchPencil">;

export type GlobalKeyboardPorts = {
  actionsRef: Current<KeyboardActions>;
  optionsOpen:boolean;
  blueprintPane():HTMLElement|null;
  documentStore:Readonly<{session:object}>;
  layoutModeRef:Current<LayoutMode>;
  rhinoOptionsRef:Current<{appearance:{language:string}}>;
  clipboardRef:Current<{meshes:readonly unknown[];curves:readonly unknown[]}>;
  subdCagesRef:Current<{size:number}>;
  sketchKeysBusy:Current<boolean>;
  interactiveSessionRef:Current<SketchSession|null>;
  viewportProfile():InteractionProfile;
  cancelInteractiveSession():void;
  exactPreviewCancel(face:undefined,label:"MakeHole"):boolean;
  log(level:"info",message:string):void;
};

type KeyboardMemory = {
  pointerOwner:{current:ClipboardPointerOwner|null};
  pencilEscapeHeld:{current:boolean};
};
export type KeyboardDom = {
  doc:Document;
  win:Window;
  isNode(value:unknown):value is Node;
  isCanvas(value:unknown):value is HTMLCanvasElement;
  isInputOrTextArea(value:unknown):boolean;
};
function nativeKeyboardDom():KeyboardDom{
  return {doc:document,win:window,isNode:(value):value is Node=>value instanceof Node,
    isCanvas:(value):value is HTMLCanvasElement=>value instanceof HTMLCanvasElement,
    isInputOrTextArea:value=>value instanceof HTMLInputElement||value instanceof HTMLTextAreaElement};
}

// Pure precedence for platform modifiers. Text edits retain native Undo/Redo;
// Save/Open remain App project commands even when a field has focus.
function modifierAction(letter:string,comma:boolean,shift:boolean,alt:boolean,objectClipboard:boolean){
  if(!objectClipboard&&(letter==="Z"||letter==="Y"))return "nativeText";
  if(letter==="Z"&&!shift)return "undo";
  if(letter==="Y"||(letter==="Z"&&shift))return "redo";
  if(letter==="B")return "Build";
  if(letter==="S"&&!shift&&!alt)return "Save";
  if(letter==="O"&&!shift&&!alt)return "Open";
  if(comma)return "Options";
  if(shift&&letter==="E")return "ZoomExtents";
  if(shift&&letter==="S")return "ZoomSelected";
}

/** Bind the App's one global routing listener. The stable action ref still
 * owns command/session semantics, including modal Esc and the Save barrier. */
export function bindGlobalKeyboard(
  ports:GlobalKeyboardPorts&KeyboardMemory,dom:KeyboardDom=nativeKeyboardDom(),
):()=>void{
  const {actionsRef,optionsOpen,blueprintPane,documentStore,layoutModeRef,rhinoOptionsRef,clipboardRef,
    subdCagesRef,sketchKeysBusy,interactiveSessionRef,viewportProfile,cancelInteractiveSession,exactPreviewCancel,log,
    pointerOwner:blueprintClipboardOwnerRef,pencilEscapeHeld}=ports;
  const {doc,win,isNode,isCanvas,isInputOrTextArea}=dom;
  let cancelledWallKey = "";
  const onKey = (e: KeyboardEvent) => {
    if (isPlatformFunctionKey(e)) return;
    if (optionsOpen) return;
    const a = actionsRef.current;
    const target = e.target as HTMLElement | null;
    const tag = target?.tagName ?? "";
    const inField =
      tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable === true;
    const key = e.key;

    // A focused field owns its composition. In particular, never re-seed
    // the command bar after it already handled a physical IME keystroke.
    if (e.defaultPrevented || (inField && isCommandImeKey(e))) return;

    const code = e.code || "";
    const keyUpper = key.length === 1 ? key.toUpperCase() : key;
    const codeLetter = /^Key([A-Z])$/.exec(code)?.[1] ?? "";
    const letter = codeLetter || (/^[A-Z]$/.test(keyUpper) ? keyUpper : "");
    const isComma = code === "Comma" || key === ",";
    const isSpace = code === "Space" || key === " " || key === "Spacebar";
    const isEnter = code === "Enter" || code === "NumpadEnter" || key === "Enter";
    const isEscape = code === "Escape" || key === "Escape";
    const isDelete = code === "Delete" || key === "Delete";
    const isBackspace = code === "Backspace" || key === "Backspace";

    if (e.ctrlKey || e.metaKey) {
      /* The CommandBar keeps focus after every command, so object clipboard
         shortcuts must still work from its (usually empty) input line —
         only a real text selection/text makes Ctrl+C/V native. */
      const isCommandInput = (target as HTMLElement | null)?.classList?.contains("command-bar__input") === true;
      const inputEl = isCommandInput ? (target as HTMLInputElement) : null;
      const hasTextSelection =
        !!inputEl &&
        typeof inputEl.selectionStart === "number" &&
        typeof inputEl.selectionEnd === "number" &&
        inputEl.selectionEnd > inputEl.selectionStart;
      const commandLineEmpty = !inputEl || inputEl.value.trim() === "";
      const objectClipboard = !inField || (isCommandInput && commandLineEmpty && !hasTextSelection);
      const modifier = modifierAction(letter,isComma,e.shiftKey,e.altKey,objectClipboard);
      if (modifier === "nativeText") return;
      if (modifier) {
        e.preventDefault();
        if (modifier === "undo") a.undo();
        else if (modifier === "redo") a.redo();
        else void a.executeRaw(modifier);
        return;
      }
      if (letter === "A") {
        const activeElement = doc.activeElement as HTMLElement | null;
        const activeIsEditable =
          isInputOrTextArea(activeElement) ||
          activeElement?.isContentEditable === true;
        if (activeIsEditable || inField) {
          /* Focus is in a text field: let the browser select its text
             (native Ctrl+A) instead of intercepting it as SelAll. */
          return;
        }
      }
      if (objectClipboard && letter === "A") {
        e.preventDefault();
        void a.executeRaw("SelAll");
        return;
      }
      if (objectClipboard && e.altKey && letter === "H") {
        e.preventDefault();
        void a.executeRaw("Show");
        return;
      }
      if (objectClipboard && letter === "H") {
        e.preventDefault();
        void a.executeRaw("Hide");
        return;
      }
      if (objectClipboard && (letter === "C" || letter === "V")) {
        const pane = blueprintPane();
        const active = doc.activeElement;
        const keyTarget = isNode(e.target) ? e.target : null;
        const neutral = !keyTarget || keyTarget === doc.body || keyTarget === doc.documentElement;
        const pointerOwner = blueprintClipboardOwnerRef.current;
        const ownsRetainedFocus = pointerOwner?.pane === pane && pointerOwner?.session === documentStore.session &&
          pointerOwner.active === active && (neutral || keyTarget === active);
        if (pane && layoutModeRef.current !== "viewport" &&
            (pane.contains(keyTarget) || (neutral && pane.contains(active)) || ownsRetainedFocus)) {
          e.preventDefault();
          if (!e.repeat) log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "蓝图暂不支持复制粘贴节点。可用「复制此节点」复制单个节点，不带连线。"
            : "Blueprint copy and paste aren’t available yet. “Duplicate this node” copies one node without wires.");
          return;
        }
      }
      /* Copy / Paste / Duplicate act on the current viewport selection. */
      if (objectClipboard && letter === "C") {
        e.preventDefault();
        a.copySelection();
        return;
      }
      if (objectClipboard && letter === "V" &&
          (!isCommandInput || clipboardRef.current.meshes.length > 0 || clipboardRef.current.curves.length > 0)) {
        e.preventDefault();
        a.pasteClipboard();
        return;
      }
      if (objectClipboard && letter === "D") {
        e.preventDefault();
        a.duplicateSelection();
        return;
      }
      return;
    }

    if (inField || e.altKey) return;

    // Let native controls and focusable ARIA widgets activate or move focus.
    // Do not preventDefault: e.g. Space clicks a button on keyup. Keep
    // viewport typing, Esc and modifier shortcuts independent.
    const isTab = code === "Tab" || key === "Tab";
    if ((isEnter || isSpace || isTab) && target?.closest?.(
      'button, a[href], summary, [role="button"], [role="link"], [role="switch"], [role="tab"], ' +
      '[role="checkbox"], [role="radio"], [role="option"], [role="slider"], [role="combobox"], ' +
      '[role="menuitem"], [role="menuitemcheckbox"], [role="menuitemradio"]'
    )) return;

    if (isCanvas(target) && target.dataset.modelViewport === "true" &&
        target === doc.activeElement && viewportProfile() === "sketchup" &&
        !doc.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) {
      const session = interactiveSessionRef.current;
      const drawing = session && !session.componentTransform && !session.facePlane && isSketchViewportTool(session.commandName);
      const action = sketchKey(e, drawing ? "drawing" : sketchKeysBusy.current || session ? "busy" : "idle");
      if (action) {
        e.preventDefault();
        if (action === "cancelDrawing") cancelInteractiveSession();
        else if (action !== "consume" && action !== session?.commandName) {
          if (drawing) cancelInteractiveSession();
          void a.executeRaw(action);
        }
        return;
      }
    }
    if (isTab && subdCagesRef.current.size > 0) {
      e.preventDefault();
      void a.executeRaw("SubDTab");
      return;
    }
    if (isEscape) {
      e.preventDefault();
      // A held Pencil Escape cannot exit the next state or clear saved picks.
      if (e.repeat && (pencilEscapeHeld.current || interactiveSessionRef.current?.sketchPencil)) return;
      if (!e.repeat) pencilEscapeHeld.current=!!interactiveSessionRef.current?.sketchPencil;
      a.escape();
      return;
    }
    if (isEnter || isSpace) {
      e.preventDefault();
      // A held confirm key must not execute a second command after a mode
      // transition. Each action needs a fresh press.
      if (!e.repeat) a.repeatLast();
      return;
    }
    if (isDelete || isBackspace) {
      e.preventDefault();
      // A held key that dismissed the preview must not delete the sources
      // on auto-repeat. A fresh Delete still uses ordinary selection rules.
      const physical = isDelete ? "Delete" : "Backspace";
      if (e.repeat && cancelledWallKey === physical) return;
      cancelledWallKey = exactPreviewCancel(undefined, "MakeHole") ? physical : "";
      if (!cancelledWallKey) a.deleteSmart();
      return;
    }
    /* Forward one physical key to the command bar from the viewport. */
    const typed = commandPhysicalText(e);
    if (/^[A-Za-z0-9_!-]$/.test(typed) || (typed && interactiveSessionRef.current)) {
      e.preventDefault();
      a.focusCommand(typed);
    }
  };
  const clearClipboardPointerOwner = () => { blueprintClipboardOwnerRef.current = null; };
  const onWindowBlur=()=>{clearClipboardPointerOwner();};
  const onClipboardPointer = (e: PointerEvent) => {
    const pane = blueprintPane();
    blueprintClipboardOwnerRef.current = pane && isNode(e.target) && pane.contains(e.target)
      ? { pane, session: documentStore.session, active: doc.activeElement }
      : null;
  };
  // The Blueprint node header prevents pointer-down default, so the old
  // canvas or empty command field can remain active. Use the most recent
  // pointer only until genuine focus or another pointer supersedes it.
  doc.addEventListener("pointerdown", onClipboardPointer, true);
  doc.addEventListener("focusin", clearClipboardPointerOwner, true);
  win.addEventListener("blur", onWindowBlur);
  win.addEventListener("keydown", onKey);
  return () => {
    doc.removeEventListener("pointerdown", onClipboardPointer, true);
    doc.removeEventListener("focusin", clearClipboardPointerOwner, true);
    win.removeEventListener("blur", onWindowBlur);
    win.removeEventListener("keydown", onKey);
  };
}
