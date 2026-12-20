import { ghImportNotice } from "../../core/blueprint/ghImportNotice";
import { readGrasshopperFile } from "../readGrasshopperFile";
import { useCallback } from "react";
import type { OpenTicket } from "../projectOpen";
import type { GrasshopperPorts } from "./exchangePorts";

export function useGrasshopperExchange({
  beginDocumentIntent, readDocumentStamp, commit, clearGhReport, projectNameRef,
  setSelectedNodeId, setActivePrompt, setLayoutMode, replaceResult, compileGraph, setFitSignal,
  log, rhinoOptionsRef, setStatus, ghFileInputRef,
}: GrasshopperPorts) {
  /* ---------------- Q-23B: Grasshopper .gh/.ghx import ----------------
     The importer module is lazy-loaded with `import()` so its gzip/MAP
     tables stay out of the entry chunk. A successful import replaces the
     blueprint graph, loads its comment groups into the editor, switches
     to the split layout and compiles immediately. */
  const importGrasshopperFile = useCallback(
    async (file: File, ticket: OpenTicket = beginDocumentIntent()): Promise<boolean> => {
      let expected = readDocumentStamp();
      const ownsDocument = () => {
        const now = readDocumentStamp();
        return ticket.current() && now.session === expected.session &&
          now.revision === expected.revision && now.graph === expected.graph;
      };
      try {
        const ghResult = await readGrasshopperFile(file);
        if (!ownsDocument()) return false;
        if (!commit({ graph: ghResult.graph, commentGroups: ghResult.commentGroups })) return false;
        expected = readDocumentStamp();
        clearGhReport();
        projectNameRef.current = ghResult.graph.name;
        setSelectedNodeId(null);
        setActivePrompt(null);
        setLayoutMode((prev) => (prev === "viewport" ? "split" : prev));
        replaceResult(null);
        const build = await compileGraph();
        if (build.state === "superseded" || !ownsDocument()) return true;
        const previewError=build.state==="ready"
          ? build.result.diagnostics.find(d=>/error/i.test(d.severity))?.message
          : build.state==="failed"?String(build.error):undefined;
        const res = build.state === "ready" && !previewError;
        if (res) setFitSignal((s) => s + 1);
        if (ghResult.warnings.length) log("error", `ImportGH warning: ${ghResult.warnings[0]}`);
        const notice = ghImportNotice(ghResult, rhinoOptionsRef.current.appearance.language === "zh-CN");
        log(
          !res ? "error" : notice ? "info" : "result",
          `ImportGH: ${notice ?? "loaded"} “${ghResult.graph.name}”` +
            `${ghResult.sourceName ? ` (${ghResult.sourceName})` : ""} — ` +
            `${ghResult.graph.nodes.length} nodes (${ghResult.mappedCount} mapped, ` +
            `${ghResult.unmappedCount} unmapped preserved), ${ghResult.graph.wires.length} wires, ` +
            `${ghResult.commentGroups.length} comment group(s).`,
          ghResult.warnings,
        );
        if (previewError) {
          log("error", "ImportGH preview: " + previewError);
          setStatus(`Imported Grasshopper graph “${ghResult.graph.name}”; exact preview unavailable.`);
        } else if (res) setStatus(notice ?? `Imported Grasshopper “${ghResult.graph.name}”.`);
        return true;
      } catch (err) {
        if (!ownsDocument()) return false;
        log(
          "error",
          `ImportGH: failed to import ${file.name} — ${err instanceof Error ? err.message : String(err)}`,
        );
        setStatus(`ImportGH failed: ${file.name}.`);
        return false;
      }
    },
    [beginDocumentIntent, clearGhReport, commit, compileGraph, log, readDocumentStamp, replaceResult],
  );

  const triggerImportGh = useCallback(() => {
    ghFileInputRef.current?.click();
    log("info", "ImportGH: choose a Grasshopper .gh or .ghx file.");
  }, [log]);
  return { importGrasshopperFile, triggerImportGh };
}
