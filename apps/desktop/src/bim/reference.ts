import { createKernelSessionV2Client } from "../api/kernelSessionV2";
import { projectKernelReadReplyV2 } from "../app/kernelReadProjectionV2";
import { encode } from "../app/exactIndustrialImportB3";
import { readLabels } from "./ifc";
import { buildIndex } from "./index";

// Never use the workbench client. Terminating this dedicated worker also
// releases its in-memory journal, including on cancellation or invalid input.
export async function loadReference(file: File, signal: AbortSignal) {
  if (signal.aborted) throw Error("Aborted");
  if (
    !file ||
    !file.size ||
    file.size > 32 * 1024 * 1024 ||
    !file.name.toLowerCase().endsWith(".ifc")
  )
    throw Error("IFC · 0–32 MiB");
  const client = createKernelSessionV2Client({
    native: false,
    timeoutMs: 180000,
  });
  const documentId = "bim-reference";
  const onAbort = () => client.dispose();
  signal.addEventListener("abort", onAbort);
  async function send(op: string, args = {}) {
    const wire = await client.send(
      JSON.stringify({ protocolVersion: 2, documentId, op, ...args }),
      signal,
    );
    if (wire.kind !== "reply") throw Error(wire.code);
    const data = JSON.parse(wire.output);
    if (!data || typeof data !== "object" || !data.ok) throw Error(data?.error?.message ?? op);
    return data;
  }
  try {
    const bytes = new Uint8Array(await file.arrayBuffer());
    await send("open");
    const prep = (
      await send("export_exact", {
        expectedRevision: 0,
        export: {
          format: "prepare_import",
          sourceFormat: "ifc",
          bytesBase64: encode(bytes),
        },
      })
    ).result;
    const command = prep && typeof prep === "object" ? prep.command : undefined;
    if (command?.type !== "import_exchange_document") throw Error("IFC");
    const { revision } = await send("execute", {
      expectedRevision: 0,
      command,
    });
    const view = projectKernelReadReplyV2(
      await send("read", { expectedRevision: revision, chordTolerance: 0.001 }),
      { documentId, revision },
    );
    if (!view?.caches.length) throw Error("IFC · 0");
    return {
      name: file.name,
      index: buildIndex(view, readLabels(new TextDecoder().decode(bytes))),
    };
  } finally {
    signal.removeEventListener("abort", onAbort);
    client.dispose();
  }
}
