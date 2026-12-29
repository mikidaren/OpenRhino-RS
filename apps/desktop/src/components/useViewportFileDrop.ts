import { isTomo3DProjectFileName } from "../core/projectFileNames";
import { useRef, useState, type DragEvent as ReactDragEvent } from "react";
import { isSupportedCadFilename } from "../viewport/studioEnv";
import type { Viewport3DProps } from "./Viewport3D";

export function useViewportFileDrop(onImportDroppedFiles: Viewport3DProps["onImportDroppedFiles"]) {
  const cadDragCounterRef = useRef(0);
  const [cadDragOver, setCadDragOver] = useState(false);
  function handleCadDragEnter(event: ReactDragEvent<HTMLDivElement>) {
    if (!event.dataTransfer || !Array.from(event.dataTransfer.types).includes("Files")) return;
    event.preventDefault();
    cadDragCounterRef.current += 1;
    setCadDragOver(true);
  }
  function handleCadDragOver(event: ReactDragEvent<HTMLDivElement>) {
    if (!event.dataTransfer || !Array.from(event.dataTransfer.types).includes("Files")) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    if (!cadDragOver) setCadDragOver(true);
  }
  function handleCadDragLeave(event: ReactDragEvent<HTMLDivElement>) {
    event.preventDefault();
    cadDragCounterRef.current = Math.max(0, cadDragCounterRef.current - 1);
    if (cadDragCounterRef.current === 0) setCadDragOver(false);
  }
  function handleCadDrop(event: ReactDragEvent<HTMLDivElement>) {
    event.preventDefault();
    cadDragCounterRef.current = 0;
    setCadDragOver(false);
    const files = Array.from(event.dataTransfer?.files ?? []).filter(file => isTomo3DProjectFileName(file.name) || isSupportedCadFilename(file.name) || /\.(dwg|skp|step|stp|ifc|gh|ghx|json|jpe?g|png)$/i.test(file.name));
    if (files.length === 0 || !onImportDroppedFiles) return;
    const maybe = onImportDroppedFiles(files, event.dataTransfer.files.length);
    if (maybe && typeof (maybe as Promise<void>).catch === "function") {
      void (maybe as Promise<void>).catch(() => undefined);
    }
  }
  return { cadDragOver, handleCadDragEnter, handleCadDragOver, handleCadDragLeave, handleCadDrop };
}
