const DWG_PREFIX_BYTES = 8192;
export const DWG_PILOT_MIN_BYTES = 16;
export const DWG_PILOT_MAX_BYTES = 256 * 1024 * 1024;
export const DWG_MAX_BYTES = DWG_PILOT_MAX_BYTES;

type PilotLease = { pilot?: boolean; versionCode?: string; current: () => boolean };

/** Probe once before allocating the full file: a DWG can have any suffix.
 * Ordinary DXF still gets its byte-for-byte original buffer, and tiny files
 * reuse the probe. Keep the decoder/diagnostic code out of the entry chunk. */
export async function readCadSource(file: Pick<File, "name" | "size" | "slice" | "arrayBuffer">) {
  const namedDwg = /\.dwg$/i.test(file.name);
  const probe = await (file.size > DWG_PREFIX_BYTES ? file.slice(0, DWG_PREFIX_BYTES) : file).arrayBuffer();
  let initial = probe;
  if (!namedDwg && probe.byteLength < file.size) {
    const { inspectDwgBytes } = await import("./dwgHeader");
    if (!inspectDwgBytes(new Uint8Array(probe, 0, 6)).isDwg) initial = await file.arrayBuffer();
  }
  let issued = false;
  const readDwgBytes = async (current: () => boolean): Promise<ArrayBuffer | null> => {
    if (issued || file.size < DWG_PILOT_MIN_BYTES || file.size > DWG_MAX_BYTES || !current()) return null;
    issued = true;
    const payload = initial.byteLength === file.size ? initial : await file.arrayBuffer();
    return current() ? payload : null;
  };
  return {
    initial,
    namedDwg,
    readDwgBytes,
    async readDwgPayload({ current }: PilotLease): Promise<ArrayBuffer | null> {
      return readDwgBytes(current);
    },
  };
}
