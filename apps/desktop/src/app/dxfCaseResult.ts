import type { createExactAppSessionV2 } from "./exactAppSessionV2";
import { exportExactExchangeV2 } from "./exactExchangeV2";
import { projectIfcSources } from "../bim/projectSources";

export type WorkbenchSession = ReturnType<typeof createExactAppSessionV2>;
export type Publication = {
  owner: object;
  documentId: string;
  revision: number;
  phase: "applied" | "undone" | "redone";
  count: number;
};
export function currentPublication(session: WorkbenchSession, p: Publication) {
  const lease = session.current();
  return (
    session.active() === p.owner &&
    lease?.documentId === p.documentId &&
    lease.revision === p.revision
  );
}
// Never let a stale result button undo an unrelated modeling operation.
export async function stepPublication(
  session: WorkbenchSession,
  p: Publication,
) {
  const owner = session.active();
  if (!owner || !currentPublication(session, p) || !owner.controller.canSave())
    return;
  const redo = p.phase === "undone";
  const result = await owner.controller.execute(
    { documentId: p.documentId, revision: p.revision },
    { type: redo ? "redo" : "undo" },
  );
  if (result.kind !== "published" || session.active() !== owner) return;
  const next: Publication = {
    ...p,
    revision: result.revision,
    phase: redo ? "redone" : "undone",
  };
  if (currentPublication(session, next)) return next;
}
export function exportResult(session: WorkbenchSession, format: "ifc" | "3dm") {
  const options =
    format === "ifc"
      ? ({
          format,
          bimSources: projectIfcSources(session.active()).map(
            (r) => r.attachment.sourceUtf8,
          ),
        } as const)
      : ({ format, version: 8 } as const);
  return exportExactExchangeV2(session, options, "BIM", (name, bytes, mime) => {
    const url = URL.createObjectURL(
      new Blob([new Uint8Array(bytes)], { type: mime }),
    );
    const el = document.createElement("a");
    el.href = url;
    el.download = name;
    el.click();
    setTimeout(() => URL.revokeObjectURL(url), 30000);
  });
}
