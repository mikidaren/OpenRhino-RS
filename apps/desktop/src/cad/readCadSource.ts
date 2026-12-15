const DWG_PREFIX_BYTES = 8192;
export const DWG_PILOT_MIN_BYTES = 128;
export const DWG_PILOT_MAX_BYTES = 2 * 1024 * 1024;

type PilotLease = { pilot: boolean; versionCode: string; current: () => boolean };

/** A named DWG is diagnostic until a live, opt-in line reader needs more.
 * Keep the existing full-file path for DXF and unclassified filenames. */
export async function readCadSource(file: Pick<File, "name" | "size" | "slice" | "arrayBuffer">) {
  const namedDwg = /\.dwg$/i.test(file.name);
  const initial = await (namedDwg ? file.slice(0,DWG_PREFIX_BYTES) : file).arrayBuffer();
  let issued = false;
  return {
    initial,
    namedDwg,
    async readDwgPayload({pilot, versionCode, current}: PilotLease): Promise<ArrayBuffer | null> {
      if (issued || !pilot || versionCode !== "AC1032" || file.size < DWG_PILOT_MIN_BYTES ||
          file.size > DWG_PILOT_MAX_BYTES || !current()) return null;
      issued = true;
      // A small probe already contains the complete file. A worker may take
      // ownership of this buffer, so never issue it a second time.
      const payload = initial.byteLength === file.size ? initial : await file.arrayBuffer();
      return current() ? payload : null;
    },
  };
}
