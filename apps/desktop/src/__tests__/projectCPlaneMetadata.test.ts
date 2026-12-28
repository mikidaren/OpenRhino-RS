import { describe, expect, it, vi } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { decodeKernelSessionProjectV2, prepareKernelSessionDownloadV2, stageColdKernelV2 } from "../app/kernelSessionProjectHostV2";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE, type CPlaneState } from "../viewport/cplane";

const origin: CPlaneState["origin"] = [2, 3, 4];
// From the stock CPlane Skew Normal=1,1,1 command, before serialization.
const skew: CPlaneState = {
  name: "Skew",
  origin,
  xAxis: [-0.7071067811865476, 0.7071067811865476, 0],
  yAxis: [-0.4082482904638631, -0.4082482904638631, 0.8164965809277261],
};
const planes: CPlaneState[] = [
  { ...WORLD_TOP_CPLANE, origin },
  { ...WORLD_FRONT_CPLANE, origin },
  skew,
];
const archive = '{"native":18446744073709551615}\n';
const lease = { documentId: "working", revision: 3 };
const fresh = "fresh";
const current = () => true;

describe("exact project CPlane metadata", () => {
  it.each(planes.map(plane => [plane.name, plane] as const))("preserves %s on Save, cold Open and Save again", async (_name, cplane) => {
    const transport = vi.fn(async (raw: string) => {
      const { op, documentId } = JSON.parse(raw);
      const fields = op === "checkpoint" ? { archive } : op === "read"
        ? { undoDepth: 3, redoDepth: 0, views: [] } : {};
      return JSON.stringify({ protocolVersion: 2, ok: true, documentId, revision: 3, result: { op, ...fields } });
    });
    const first = await prepareKernelSessionDownloadV2(transport, lease, () => ({ name: "Frame", cplane }), current);
    expect(decodeKernelSessionProjectV2(first.text)).toMatchObject({
      kind: "session", archive: { kernelCheckpoint: archive, projectMetadata: { cplane } },
    });
    const reopened = await stageColdKernelV2(first.text, transport, { documentId: fresh, chordTolerance: .001, current });
    expect(reopened.projectMetadata.cplane).toStrictEqual(cplane);
    const second = await prepareKernelSessionDownloadV2(transport, reopened, () => reopened.projectMetadata, current);
    const saved = JSON.parse(second.text);
    expect(saved.projectMetadata.cplane).toStrictEqual(cplane);
    expect(saved.kernelCheckpoint).toBe(archive);
    expect(transport.mock.calls.map(([raw]) => JSON.parse(raw).op)).toEqual(["checkpoint", "stage_open", "read", "checkpoint"]);
  });

  it("keeps repairing legacy skewed axes on read but never silently replaces them during exact Save", async () => {
    const legacy: CPlaneState = { name: "Legacy", origin, xAxis: [2, 0, 0], yAxis: [1, 3, 0] };
    const envelope = JSON.parse(serializeTomo3DProjectStrict({ name: "Legacy" }));
    const loaded = deserializeTomo3DProject(JSON.stringify({ ...envelope, cplane: legacy }));
    expect(loaded).toMatchObject({ ok: true, project: {
      cplane: { name: "Legacy", origin, xAxis: [1, 0, 0], yAxis: [0, 1, 0] },
    } });
    const transport = vi.fn(async () => "");
    await expect(prepareKernelSessionDownloadV2(transport, lease, () => ({ name: "Legacy", cplane: legacy }), current))
      .rejects.toThrow(/cannot be preserved: cplane/);
    expect(transport).not.toHaveBeenCalled();
  });
});
