import type { AgentAttachment } from "../components/NativeTomoAIPanel";

const MiB = 1024 * 1024;
export type LocalAttachmentKind = "image" | "pdf" | "dwg" | "dxf";
type TransferRequest =
  | { action: "begin"; name: string; kind: LocalAttachmentKind; bytes: number }
  | { action: "chunk"; id: string; offset: number; base64: string }
  | { action: "finish" | "cancel"; id: string };
export async function encodeAttachmentBlob(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const chunks: string[] = [];
  for (let i = 0; i < bytes.length; i += 32768) chunks.push(String.fromCharCode(...bytes.subarray(i, i + 32768)));
  return btoa(chunks.join(""));
}
/** Read only one bounded selected-file slice per IPC request. */
export async function transferLocalAttachment(
  file: File, kind: LocalAttachmentKind, send: (request: TransferRequest) => Promise<unknown>,
): Promise<AgentAttachment> {
  if (file.size <= 0) throw Error("Selected file is empty");
  // The local native owner validates its actual format-specific file limit at begin.
  const opened = await send({ action: "begin", name: file.name, kind, bytes: file.size }) as { id: string };
  const id = opened.id;
  try {
    for (let offset = 0; offset < file.size; offset += MiB) {
      await send({ action: "chunk", id, offset, base64: await encodeAttachmentBlob(file.slice(offset, offset + MiB)) });
    }
    return await send({ action: "finish", id }) as AgentAttachment;
  } catch (error) {
    await send({ action: "cancel", id }).catch(() => {});
    throw error;
  }
}