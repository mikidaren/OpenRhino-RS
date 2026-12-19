import { useEffect,useRef } from "react";
import { bindGlobalKeyboard,type GlobalKeyboardPorts } from "./globalKeyboard";

export function useGlobalKeyboard(ports:GlobalKeyboardPorts){
  const pointerOwner=useRef<{pane:HTMLElement;session:object;active:Element|null}|null>(null);
  const pencilEscapeHeld=useRef(false);
  const {actionsRef,optionsOpen,blueprintPane,documentStore,layoutModeRef,rhinoOptionsRef,clipboardRef,subdCagesRef,
    sketchKeysBusy,interactiveSessionRef,viewportProfile,cancelInteractiveSession,exactPreviewCancel,log}=ports;
  useEffect(()=>bindGlobalKeyboard({
    actionsRef,optionsOpen,blueprintPane,documentStore,layoutModeRef,rhinoOptionsRef,clipboardRef,subdCagesRef,
    sketchKeysBusy,interactiveSessionRef,viewportProfile,cancelInteractiveSession,exactPreviewCancel,log,
    pointerOwner,pencilEscapeHeld,
  }),[actionsRef,optionsOpen,blueprintPane,documentStore,layoutModeRef,rhinoOptionsRef,clipboardRef,subdCagesRef,
    sketchKeysBusy,interactiveSessionRef,viewportProfile,cancelInteractiveSession,exactPreviewCancel,log]);
}
