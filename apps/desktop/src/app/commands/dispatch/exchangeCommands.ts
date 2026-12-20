import { findOptString } from "../../sceneHelpers";
import { selectedOption } from "../../dxfScope";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { SheetView } from "../../../core/geometry/cadIoR6";

export interface FileExchangePorts {
  fileInputRef: React.MutableRefObject<HTMLInputElement | null>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  doExport: (kind: "step" | "iges" | "obj" | "stl" | "dxf" | "gltf" | "glb" | "ply" | "svg" | "pdf" | "3dm", dxfMode?: "auto" | "selected" | "all", sheetView?: SheetView) => Promise<void>;
}
export interface FileExchangeInput {
  name: string;
  options: Record<string, string>;
}

export function routeFileExchange(ports: FileExchangePorts, input: FileExchangeInput): CommandRouteResult {
  const {
    fileInputRef, log, doExport,
  } = ports;
  const { name, options } = input;
  /* ---- File / Import & export ---- */
  if (name === "Import" || name === "ImportDXF" || name === "ImportPLY") {
    if (fileInputRef.current) {
      fileInputRef.current.accept =
        name === "ImportDXF"
          ? ".dxf"
          : name === "ImportPLY"
            ? ".ply"
            : ".dxf,.ply,.obj,.stl,.gltf,.glb,.svg,.off,.3dm,.step,.stp,.iges,.json,.gh,.ghx,.jpg,.jpeg,.png,.skp";
    }
    fileInputRef.current?.click();
    log(
      "info",
      name === "ImportDXF"
        ? "ImportDXF: choose a .dxf file."
        : name === "ImportPLY"
          ? "ImportPLY: choose a .ply file."
          : "Import: choose geometry, a JPG/PNG tracing reference, or a Grasshopper .gh/.ghx file (STEP uses the exact kernel; IGES needs the desktop app).",
    );
    return;
  }
  if (name === "ExportSTEP") return (async () => {
    await doExport("step");
    return;
  })();
  if (name === "ExportIGES") return (async () => {
    await doExport("iges");
    return;
  })();
  if (name === "ExportOBJ" || name === "ExportSTL") return (async () => {
    const mode = selectedOption(findOptString(options, ["SelectedOnly"]), "auto");
    if (!mode) { log("error",`${name}: use SelectedOnly=Yes or No.`); return; }
    await doExport(name === "ExportOBJ" ? "obj" : "stl", mode);
    return;
  })();
  if (name === "ExportDXF") return (async () => {
    const mode = selectedOption(findOptString(options, ["SelectedOnly"]), "auto");
    if (!mode) { log("error","ExportDXF: use SelectedOnly=Yes or No."); return; }
    await doExport("dxf", mode);
    return;
  })();
  if (name === "ExportGLTF") return (async () => {
    await doExport("gltf");
    return;
  })();
  if (name === "ExportGLB") return (async () => {
    await doExport("glb");
    return;
  })();
  if (name === "ExportPLY") return (async () => {
    await doExport("ply");
    return;
  })();
  if (name === "ExportSVG" || name === "ExportPDF") return (async () => {
    const view = (findOptString(options, ["View"]) ?? "top").trim().toLowerCase();
    if (view !== "top" && view !== "front" && view !== "right") {
      log("error", `${name}: use View=Top, View=Front or View=Right.`);
      return;
    }
    await doExport(name === "ExportSVG" ? "svg" : "pdf", "auto", view);
    return;
  })();
  if (name === "Export3DM") return (async () => {
    await doExport("3dm");
    return;
  })();
  return NEXT_COMMAND;
}
