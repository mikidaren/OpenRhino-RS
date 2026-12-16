const DWG_PREFIX_BYTES = 8192;
export const DWG_PILOT_MIN_BYTES = 128;
export const DWG_PILOT_MAX_BYTES = 2 * 1024 * 1024;

type PilotLease = { pilot: boolean; partial2010?: boolean; versionCode: string; current: () => boolean };

/** Probe once before allocating the full file: a DWG can have any suffix.
 * Ordinary DXF still gets its byte-for-byte original buffer, and tiny files
 * reuse the probe. Keep the decoder/diagnostic code out of the entry chunk. */
export async function readCadSource(file: Pick<File, "name" | "size" | "slice" | "arrayBuffer">) {
  const namedDwg = /\.dwg$/i.test(file.name);
  const probe = await (file.size > DWG_PREFIX_BYTES ? file.slice(0,DWG_PREFIX_BYTES) : file).arrayBuffer();
  let initial = probe;
  if (!namedDwg && probe.byteLength < file.size) {
    const { inspectDwgBytes } = await import("./tomoCad");
    if (!inspectDwgBytes(new Uint8Array(probe, 0, 6)).isDwg) initial = await file.arrayBuffer();
  }
  let issued = false;
  return {
    initial,
    namedDwg,
    async readDwgPayload({pilot, partial2010, versionCode, current}: PilotLease): Promise<ArrayBuffer | null> {
      const eligible = (pilot && versionCode==="AC1032") || (partial2010 && versionCode==="AC1024");
      if (issued || !eligible || file.size < DWG_PILOT_MIN_BYTES ||
          file.size > DWG_PILOT_MAX_BYTES || !current()) return null;
      issued = true;
      // A small probe already contains the complete file. A worker may take
      // ownership of this buffer, so never issue it a second time.
      const payload = initial.byteLength === file.size ? initial : await file.arrayBuffer();
      return current() ? payload : null;
    },
  };
}
