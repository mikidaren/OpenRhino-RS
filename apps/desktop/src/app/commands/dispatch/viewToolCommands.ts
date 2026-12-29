import type { CommandLog } from "./commandContracts";
import type { captureFacePick } from "../../rhino/pushPullEdit";
import { RHINO_COMMAND_CATALOG,resolveCommandInput,type ParsedCommand,type RhinoCommandSpec } from "../../../rhino/commands";
import { readPushPullInput,createPushPullTextIntent } from "../../rhino/pushPullInput";
import { insetRatio } from "../../../rhino/insetRatio";
import { CAMERA_BY_COMMAND } from "../../constants";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { CameraPreset,ViewportLayout,RhinoOptionsState,InteractiveSessionState,SubObjectSelection } from "../../../types/blueprint";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";
import type { ActivePromptState } from "../../../components/CommandBar";
import type { Pt,DockTab } from "../../types";
import type { NamedViewBookmark } from "../../../components/NamedViewsPopover";

export interface ViewToolsPorts {
  setCameraPreset: React.Dispatch<React.SetStateAction<CameraPreset>>;
  setViewportLayout: React.Dispatch<React.SetStateAction<ViewportLayout>>;
  setFitSignal: React.Dispatch<React.SetStateAction<number>>;
  setFitSelectedSignal: React.Dispatch<React.SetStateAction<number>>;
  setOptionsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setOptionsSection: React.Dispatch<React.SetStateAction<string | undefined>>;
  setCaptureSignal: React.Dispatch<React.SetStateAction<number>>;
  viewportCameraAction?: (action: "undoView" | "redoView" | "zoomWindow") => boolean;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  setActivePrompt: React.Dispatch<React.SetStateAction<(ActivePromptState & { surfaceDrawing?: { session: InteractiveSessionState; rim: Pt[]; height(point: Pt): number; current(): boolean; pick(point: Pt): void; } | undefined; }) | null>>;
  pendingPushPull: React.MutableRefObject<object | null>;
  setLastCommand: React.Dispatch<React.SetStateAction<string | null>>;
  setNamedViewsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  namedViewsOpenRef: React.MutableRefObject<boolean>;
  namedViewsRef: React.MutableRefObject<NamedViewBookmark[]>;
  setShortcutsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setRightDockOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setDockTab: React.Dispatch<React.SetStateAction<DockTab>>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  lastExecutedRef: React.MutableRefObject<ParsedCommand | null>;
  coldIntent: React.MutableRefObject<{ stopped: boolean; }>;
  log: CommandLog;
  pickedFace: React.MutableRefObject<ReturnType<typeof captureFacePick>>;
  handleSubObjectPushPull: (sub: SubObjectSelection, distance: number, extrude: boolean) => void;
  handleSubObjectInset: (ratio: number) => void;
}
export interface ViewToolsInput {
  parsed: ParsedCommand;
  spec: RhinoCommandSpec;
  name: string;
}

export function routeViewTools(ports: ViewToolsPorts, input: ViewToolsInput): CommandRouteResult {
  const {
    setCameraPreset, setViewportLayout, setFitSignal, setFitSelectedSignal, setOptionsOpen,
    setOptionsSection, setCaptureSignal, rhinoOptionsRef, exactRegistry, setActivePrompt,
    pendingPushPull, setLastCommand, setNamedViewsOpen, namedViewsOpenRef, namedViewsRef,
    setShortcutsOpen, setRightDockOpen, setDockTab, interactiveSessionRef, subObjectRef,
    lastExecutedRef, coldIntent, log, pickedFace, handleSubObjectPushPull, handleSubObjectInset,
  } = ports;
  const { parsed, spec, name } = input;
  if (name === "Help") {
    setShortcutsOpen(true);
    log(
      "info",
      `Help: ${RHINO_COMMAND_CATALOG.length} Rhino commands loaded. ` +
        "Type any command (or alias like ZE/M/CO) in the Command: line; interactive commands open ( Key=Value ) options — Enter/Space accepts, Esc cancels.",
    );
    return;
  }

  /* ---- View ---- */
  if (name === "NamedView") {
    /* Toggle via refs + log so this branch needs no late-bound closure. */
    const next = !namedViewsOpenRef.current;
    namedViewsOpenRef.current = next;
    setNamedViewsOpen(next);
    log(
      "result",
      next
        ? `NamedView: panel open — save the current camera angle, then restore/delete bookmarks (${namedViewsRef.current.length} saved).`
        : "NamedView: panel closed.",
    );
    return;
  }
  if (name === "ZoomExtents") {
    setFitSignal((s) => s + 1);
    log("result", "ZoomExtents: fitting all objects in view.");
    return;
  }
  if (name === "ZoomSelected") {
    setFitSelectedSignal((s) => s + 1);
    log("result", "ZoomSelected: fitting the selection in view.");
    return;
  }
  if (name === "Zoom") {
    const mode = (parsed.rawArgs || "").trim().toLowerCase();
    if (mode === "selected" || mode === "s") {
      setFitSelectedSignal((s) => s + 1);
      log("result", "Zoom Selected: fitting the selection in view.");
    } else if (mode === "window" || mode === "w") {
      ports.viewportCameraAction?.("zoomWindow");
      log("info", "Zoom Window: drag a rectangle in the viewport.");
    } else {
      setFitSignal((s) => s + 1);
      log("result", "Zoom Extents: fitting all objects in view.");
    }
    return;
  }
  if (name === "ZoomTarget") {
    if (ports.viewportCameraAction?.("zoomWindow")) log("info", "ZoomTarget: drag a target window in the viewport.");
    else setFitSelectedSignal((s) => s + 1);
    return;
  }
  if (name === "UndoView" || name === "RedoView") {
    const ok = ports.viewportCameraAction?.(name === "UndoView" ? "undoView" : "redoView");
    log(ok ? "result" : "info", ok ? `${name}: view restored.` : `${name}: no view history available.`);
    return;
  }
  if (name === "DisplayModes") {
    setOptionsSection("display");
    setOptionsOpen(true);
    log("result", "DisplayModes: opened Display Options.");
    return;
  }
  if (name === "4View") {
    setViewportLayout("4view");
    log("result", "4View: Top / Perspective / Front / Right split viewports.");
    return;
  }
  const cameraPresetCmd = CAMERA_BY_COMMAND[name];
  if (cameraPresetCmd) {
    setViewportLayout("single");
    setCameraPreset(cameraPresetCmd);
    log("result", `Viewport: ${name}.`);
    return;
  }

  /* ---- Options / Sun / ViewCapture / Sub-Object PushPull & Inset ---- */
  if (name === "Options") {
    setOptionsSection(undefined);
    setOptionsOpen(true);
    log("result", "Options: Rhino Options dialog opened (Ctrl+,).");
    return;
  }
  /* `Sun`/`SunStudy` are handled earlier (Q-20B intercept before the
     lazy gap-fill packs toggles the floating SunStudyPanel); the deep
     Render & Sun settings remain available via Options. */
  if (name === "ViewCaptureToFile") {
    setCaptureSignal((s) => s + 1);
    log("info", "ViewCaptureToFile: capturing viewport to PNG…");
    return;
  }
  if (name === "PushPull") {
    if (pendingPushPull.current) {
      pendingPushPull.current=null;
      setActivePrompt(prev=>prev?.spec.name==="PushPull" ? null : prev);
    }
    const sub=subObjectRef.current;
    if (!sub) {
      log("info","Ctrl+Shift+Click any face on a solid to select it, then drag the Gumball or enter PushPull <distance>.");
      setRightDockOpen(true);
      setDockTab("properties");
      return;
    }
    const settings=rhinoOptionsRef.current;
    const units=settings.units;
    const input=readPushPullInput(parsed,units,settings.modelingAids.pushPullMode!=="extend");
    const zh=settings.appearance.language==="zh-CN";
    const prompt=zh ? "PushPull：输入非零的有符号距离（如 -500mm 或 2m），Enter 确认，Esc 取消。"
      : "PushPull: enter a nonzero signed distance (e.g. -500mm or 2m). Enter confirms; Esc cancels.";
    if (input.kind==="invalid") {
      log("error",prompt);
      return;
    }
    if (input.kind==="ready") {
      handleSubObjectPushPull(sub,input.distance,input.extrude);
      return;
    }
    if (parsed.inMacro) {
      coldIntent.current.stopped=true;
      log("error",zh ? "PushPull：宏中必须明确输入距离。宏已停止。" : "PushPull requires an explicit distance in a macro. Macro stopped.");
      return;
    }
    const pick=pickedFace.current;
    const stale=zh ? "PushPull：选择或工程已改变，请重新选面。"
      : "PushPull: selection or document changed. Select the face again.";
    if (!pick?.current()) {
      log("error",stale);
      return;
    }
    const owner={};
    pendingPushPull.current=owner;
    const isCurrent=()=>pendingPushPull.current===owner && pickedFace.current===pick &&
      subObjectRef.current===sub && pick.current() && rhinoOptionsRef.current.units===units &&
      !interactiveSessionRef.current && !exactRegistry.current;
    const take=createPushPullTextIntent(units,input.extrude,isCurrent);
    setActivePrompt({spec:{...spec,prompt,options:[]},values:{},isCurrent,staleMessage:stale,
      submitText:(text)=>{
        const reply=take(text);
        if (reply.kind==="prompt" || reply.kind==="invalid") { log("info",prompt);return; }
        pendingPushPull.current=null;
        setActivePrompt(null);
        if (reply.kind==="stale") { log("error",stale);return; }
        lastExecutedRef.current=resolveCommandInput(
          `PushPull Distance=${reply.distance}m Mode=${reply.extrude ? "Extrude" : "Extend"}`);
        setLastCommand("PushPull");
        log("command","PushPull "+text);
        handleSubObjectPushPull(sub,reply.distance,reply.extrude);
      }});
    log("info",prompt);
    return;
  }
  if (name === "Inset") {
    if (!subObjectRef.current) {
      log(
        "info",
        "Ctrl+Shift+Click any face on a solid to select it, then run Inset <ratio> (e.g. Inset 0.2).",
      );
      setRightDockOpen(true);
      setDockTab("properties");
      return;
    }
    const ratio=insetRatio(parsed.rawArgs);
    if (ratio===null) {
      const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
      log("info",zh ? "Inset：请输入 0.01 至 0.9 的比例，例如 Inset 0.2。未修改模型。"
        : "Inset: enter a ratio from 0.01 to 0.9, e.g. Inset 0.2. No geometry changed.");
      return;
    }
    handleSubObjectInset(ratio);
    return;
  }
  return NEXT_COMMAND;
}
