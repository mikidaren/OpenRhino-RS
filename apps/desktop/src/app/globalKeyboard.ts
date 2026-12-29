import {rhinoCameraKey} from "./rhinoCameraKeyBindings";
import type {ViewportCameraActionPort} from "../viewport/viewportCameraActions";
import type { InteractiveSessionState } from "../types/blueprint";
import { commandPhysicalText,isCommandImeKey,isEmptyCommandDraft } from "../rhino/commandPhysicalKeys";
import { isSketchViewportTool,sketchKey } from "../viewport/sketchKeys";
import type { InteractionProfile } from "../viewport/interactionProfile";
import { isPlatformFunctionKey,resolveRhinoPlatformShortcut,type RhinoPlatformShortcut } from "./platformKeys";
import type { KeyboardActions,LayoutMode } from "./types";

type Current<T> = Readonly<{current:T}>;
type ClipboardPointerOwner = {pane:HTMLElement;session:object;active:Element|null};
type KeyboardSession = Pick<InteractiveSessionState,"commandName"|"componentTransform"|"facePlane"|"sketchPencil"|"exactCurveConstruction">;

export type RhinoEditShortcut = "Group"|"Ungroup"|"Join"|"Cut"|"Lock"|"UnlockAll"|"UnlockSelected"|"ShowSelected"|"Split"|"Block";
export type RhinoDisplayShortcut = "wireframe"|"shaded"|"rendered"|"ghosted"|"xray";
const displayKeys: Readonly<Partial<Record<string,RhinoDisplayShortcut>>> = {
  W:"wireframe",S:"shaded",R:"rendered",G:"ghosted",X:"xray",
};
const editKeys: Readonly<Partial<Record<string,RhinoEditShortcut>>> = {
  G:"Group","Shift+G":"Ungroup",J:"Join",X:"Cut",L:"Lock","Alt+L":"UnlockAll","Shift+L":"UnlockSelected",
  "Shift+H":"ShowSelected","Shift+S":"Split",B:"Block",
};
const modalSelector='dialog[open], [aria-modal="true"]:not([hidden])';
const pointDraftUndoCommands=new Set([
  "Point","Points","Line","Polyline","Curve","InterpCrv","NurbsCurve",
  "LineBothSides","LineVertical","LineAngled","LineBisector","LineFourPoint","LineThroughPt",
  "Parabola","Hyperbola","Catenary","Conic","HandleCurve","CurveThroughPt",
  "Rectangle","Polygon","Circle","CircleDiameter","Circle3Pt","Arc","ArcCenter","Arc3Pt","Ellipse","Helix","Spiral",
  "Plane3Point","PlaneVertical","SrfPt","Cylinder","Cone","Sphere","Trim","Split",
]);

export type GlobalKeyboardPorts = {
  actionsRef: Current<KeyboardActions>;
  optionsOpen:boolean;
  blueprintPane():HTMLElement|null;
  documentStore:Readonly<{session:object}>;
  layoutModeRef:Current<LayoutMode>;
  rhinoOptionsRef:Current<{appearance:{language:string}}>;
  clipboardRef:Current<{meshes:readonly unknown[];curves:readonly unknown[]}>;
  hasExactClipboard?:()=>boolean;
  isExactDocument?:()=>boolean;
  hasExactSubD?:()=>boolean;
  subdCagesRef:Current<{size:number}>;
  sketchKeysBusy:Current<boolean>;
  interactiveSessionRef:Current<KeyboardSession|null>;
  viewportProfile():InteractionProfile;
  nativeDesktop?:boolean;
  rhinoPlatformShortcut?:(command:RhinoPlatformShortcut)=>boolean;
  rhinoEditShortcut?:(command:RhinoEditShortcut)=>boolean;
  rhinoDisplayShortcut?:(mode:RhinoDisplayShortcut)=>boolean;
  viewportCameraAction?:ViewportCameraActionPort;
  viewportDirectionLock?:()=>boolean;
  openSketchUpMaterials?:()=>void;
  toggleSketchUpXRay?:()=>void;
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
type BoundKeyboardPorts = GlobalKeyboardPorts&KeyboardMemory;
export function bindGlobalKeyboard(
  source:BoundKeyboardPorts|(()=>BoundKeyboardPorts),dom:KeyboardDom=nativeKeyboardDom(),
):()=>void{
  const readPorts=typeof source==="function"?source:()=>source;
  const {pointerOwner:blueprintClipboardOwnerRef,pencilEscapeHeld}=readPorts();
  const {doc,win,isNode,isCanvas,isInputOrTextArea}=dom;
  let cancelledWallKey="";
  const claimedKeys=new Map<string,string>();
  const physicalKey=(event:KeyboardEvent)=>event.code||event.key;
  const releaseKey=(event:KeyboardEvent)=>claimedKeys.delete(physicalKey(event));
  const onKey = (e: KeyboardEvent) => {
    const {
      actionsRef,optionsOpen,blueprintPane,documentStore,layoutModeRef,rhinoOptionsRef,clipboardRef,hasExactClipboard,isExactDocument,hasExactSubD,
      subdCagesRef,sketchKeysBusy,interactiveSessionRef,viewportProfile,cancelInteractiveSession,exactPreviewCancel,log,
      nativeDesktop=false,rhinoPlatformShortcut,rhinoEditShortcut,rhinoDisplayShortcut,viewportCameraAction,viewportDirectionLock,openSketchUpMaterials,toggleSketchUpXRay,
    }=readPorts();
    if (e.defaultPrevented || optionsOpen || doc.querySelector(modalSelector) || isCommandImeKey(e) ||
        e.key === "AltGraph" || e.getModifierState?.("AltGraph")) return;
    const a = actionsRef.current;
    const target = e.target as HTMLElement | null;
    const tag = target?.tagName ?? "";
    const inField =
      tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable === true;
    const key = e.key;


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

    const rhino=viewportProfile()==="rhino", active=doc.activeElement;
    const keyTarget=isNode(e.target)?e.target:null;
    const neutral=!keyTarget||keyTarget===doc.body||keyTarget===doc.documentElement;
    const modelFocus=isCanvas(active)&&active.dataset.modelViewport==="true"&&(neutral||keyTarget===active);
    const pane=layoutModeRef.current==="viewport"?null:blueprintPane();
    const graphFocus=!!pane&&pane.contains(active)&&(neutral||pane.contains(keyTarget));
    const graphKeyScope=graphFocus&&!inField&&!isInputOrTextArea(active)&&
      (active as HTMLElement|null)?.tagName!=="SELECT"&&!(active as HTMLElement|null)?.isContentEditable;
    const scopedModel=rhino&&!inField&&modelFocus&&!graphFocus;
    const claim=(id:string,action:()=>boolean|undefined)=>{
      const physical=physicalKey(e);
      if(e.repeat){
        // Consume only a key that this scope already admitted, without
        // applying a second edit or triggering browser fallback on hold.
        if(claimedKeys.get(physical)!==id)return false;
        e.preventDefault();return true;
      }
      claimedKeys.delete(physical);
      if(!action())return false;
      claimedKeys.set(physical,id);e.preventDefault();return true;
    };

    const cameraKey=rhino?rhinoCameraKey(e):undefined;
    if(cameraKey){if(scopedModel)claim("camera:"+cameraKey,()=>viewportCameraAction?.(cameraKey));return;}

    const platform=rhino&&!inField?resolveRhinoPlatformShortcut(e,nativeDesktop):undefined;
    if(platform){
      const cameraOnly=platform.startsWith("Max")||platform==="NextViewport"||platform==="PreviousViewport"||platform==="ZoomWindow";
      if(scopedModel||(!cameraOnly&&graphKeyScope))claim("platform:"+platform,()=>rhinoPlatformShortcut?.(platform));
      return;
    }
    if(isPlatformFunctionKey(e))return;

    if(rhino&&(e.ctrlKey||e.metaKey)){
      if (e.ctrlKey===e.metaKey) return;
      const shift=e.shiftKey, alt=e.altKey;
      if (!shift&&!alt&&letter==="B"&&graphKeyScope) {
        claim("blueprint:build",()=>{void a.executeRaw("Build");return true;});return;
      }
      const edit=editKeys[(shift?"Shift+":"")+(alt?"Alt+":"")+letter];
      if(edit){
        if(scopedModel)claim("edit:"+edit,()=>rhinoEditShortcut?.(edit));
        return;  // Never let conflicting legacy routes fire in Rhino.
      }
      if(letter==="B")return;
      const display=!shift&&alt&&e.ctrlKey?displayKeys[letter]:undefined;
      if(display){if(scopedModel)claim("display:"+display,()=>rhinoDisplayShortcut?.(display));return;}
      if(!shift&&!alt&&letter==="M"){
        if(scopedModel)claim("camera:maximize",()=>viewportCameraAction?.("maximize"));
        return;
      }
      // Local graph undo/selection/delete must never mutate the model.
      if(graphFocus&&letter!=="C"&&letter!=="V"&&letter!=="O"&&letter!=="S"&&!isComma)return;
      if(alt&&(letter!=="H"||shift))return;
    }

    if (e.ctrlKey || e.metaKey) {
      if(!rhino&&graphFocus&&letter!=="C"&&letter!=="V"&&letter!=="O"&&letter!=="S"&&!isComma)return;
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
        if (modifier === "undo") {
          const session=interactiveSessionRef.current;
          if(session?.exactCurveConstruction && pointDraftUndoCommands.has(session.commandName))
            session.exactCurveConstruction.text(rhino?"Undo":"u");
          else a.undo();
        }
        else if (modifier === "redo") a.redo();
        else if (!e.repeat) void a.executeRaw(modifier);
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
        if (!e.repeat) void a.executeRaw("SelAll");
        return;
      }
      if (objectClipboard && e.altKey && letter === "H") {
        e.preventDefault();
        if (!e.repeat) void a.executeRaw("Show");
        return;
      }
      if (objectClipboard && letter === "H") {
        e.preventDefault();
        if (!e.repeat) void a.executeRaw("Hide");
        return;
      }
      if (objectClipboard && (letter === "C" || letter === "V")) {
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
          (!isCommandInput || !!hasExactClipboard?.() || (!isExactDocument?.() && (clipboardRef.current.meshes.length > 0 || clipboardRef.current.curves.length > 0)))) {
        e.preventDefault();
        if (!e.repeat) a.pasteClipboard();
        return;
      }
      if (objectClipboard && letter === "D") {
        e.preventDefault();
        if (!e.repeat) a.duplicateSelection();
        return;
      }
      if (!rhino && !e.altKey && !inField && modelFocus && !graphFocus && letter === "G") {
        e.preventDefault();
        if (!e.repeat) void a.executeRaw(e.shiftKey ? "Ungroup" : "Group");
        return;
      }
      return;
    }

    const commandDelete=(isDelete||isBackspace)&&!e.shiftKey&&target===active&&tag==="INPUT"&&
      target?.classList.contains("command-bar__input")&&isEmptyCommandDraft(target as HTMLInputElement);
    if ((inField&&!commandDelete) || e.altKey || (rhino&&graphFocus)) return;
    if(!inField&&modelFocus&&!graphFocus&&!e.shiftKey&&(key==="Home"||key==="End")){
      claim("camera:"+key,()=>viewportCameraAction?.(key==="Home"?"undoView":"redoView"));
      return;
    }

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
      const drawing = session && !session.componentTransform && !session.facePlane && (session as {options?:{__selecting?:string}}).options?.__selecting !== "Yes";
      const action = sketchKey(e, drawing ? "drawing" : sketchKeysBusy.current || session ? "busy" : "idle");
      if (action) {
        e.preventDefault();
        if (action === "cancelDrawing") cancelInteractiveSession();
        else if (action === "materials") {
          if (drawing) cancelInteractiveSession();
          openSketchUpMaterials?.();
        } else if (action === "toggleXRay") toggleSketchUpXRay?.();
        else if (action !== "consume" && action !== session?.commandName) {
          if (drawing) cancelInteractiveSession();
          void a.executeRaw(action);
        }
        return;
      }
    }
    if(isTab&&scopedModel&&!e.shiftKey&&claim("model:direction",()=>viewportDirectionLock?.()))return;
    if (isTab && (rhino ? scopedModel&&!e.shiftKey&&!e.repeat : !e.repeat&&!e.shiftKey&&isCanvas(active)) && (subdCagesRef.current.size > 0 || !!hasExactSubD?.())) {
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
      if (e.repeat && (commandDelete || cancelledWallKey === physical)) return;
      cancelledWallKey = exactPreviewCancel(undefined, "MakeHole") ? physical : "";
      if (!cancelledWallKey) a.deleteSmart();
      return;
    }
    /* Forward one physical key to the command bar from the viewport. */
    const typed = commandPhysicalText(e);
    if (/^[A-Za-z0-9_!*/-]$/.test(typed) || (typed && interactiveSessionRef.current)) {
      e.preventDefault();
      a.focusCommand(typed);
    }
  };
  const clearClipboardPointerOwner = () => { blueprintClipboardOwnerRef.current = null; };
  const onWindowBlur=()=>{claimedKeys.clear();clearClipboardPointerOwner();};
  const onClipboardPointer = (e: PointerEvent) => {
    const {blueprintPane,documentStore}=readPorts();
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
  win.addEventListener("keyup", releaseKey);
  return () => {
    doc.removeEventListener("pointerdown", onClipboardPointer, true);
    doc.removeEventListener("focusin", clearClipboardPointerOwner, true);
    win.removeEventListener("blur", onWindowBlur);
    win.removeEventListener("keydown", onKey);
    win.removeEventListener("keyup", releaseKey);
  };
}
