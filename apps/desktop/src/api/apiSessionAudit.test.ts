import { describe, expect, it, vi } from "vitest";
import { matchesSurfacePreparationV2 } from "./kernelPreparedSurfaceV2";
import {
  isProjectedCurveV2,
  matchesProjectionPreparationV2,
  preparedProjectionBatchV2,
} from "./kernelProjectPullV2";
import { createKernelSessionV2Client } from "./kernelSessionV2";

function web() {
  const worker = {
    onmessage: null as ((event: { data: unknown }) => void) | null,
    onerror: null as ((event: Event) => void) | null,
    onmessageerror: null as ((event: MessageEvent) => void) | null,
    postMessage: vi.fn(),
    terminate: vi.fn(),
  };
  const invokeNative = vi.fn();
  const client = createKernelSessionV2Client({ native: false, invokeNative, makeWorker: () => worker as unknown as Worker });
  const respond = (id: number, output: string) => worker.onmessage?.({ data: { id, output } });
  return { worker, client, respond, invokeNative };
}

const raw = (documentId: string, op: string, expectedRevision?: number) =>
  JSON.stringify({ protocolVersion: 2, documentId, op, expectedRevision });

const reply = (documentId: string, op: string, revision: number) =>
  JSON.stringify({ protocolVersion: 2, ok: true, documentId, result: { op }, revision });

describe("api session audit", () => {
  it("v2 rejects non-finite project_curve directions", async () => {
    const { client, respond } = web();
    const opened = client.send(raw("doc", "open"));
    respond(1, reply("doc", "open", 0));
    await opened;
    const request = JSON.stringify({
      protocolVersion: 2, documentId: "doc", op: "prepare_surface_feature", expectedRevision: 0,
      feature: { type: "project_curve", bodyId: "b", direction: { x: NaN, y: 0, z: 0 }, profile: "p", target: { body: "t", face: "f" } },
    });
    expect(await client.send(request)).toMatchObject({ code: "invalidRequest" });
  });

  it("v2 accepts finite project_curve directions through parseHeader", async () => {
    const { client, respond } = web();
    const opened = client.send(raw("doc", "open"));
    respond(1, reply("doc", "open", 0));
    await opened;
    const request = JSON.stringify({
      protocolVersion: 2, documentId: "doc", op: "prepare_surface_feature", expectedRevision: 0,
      feature: { type: "project_curve", bodyId: "b", direction: { x: 1, y: 0, z: 0 }, profile: "p", target: { body: "t", face: "f" } },
    });
    const sent = client.send(request);
    respond(2, JSON.stringify({ protocolVersion: 2, documentId: "doc", ok: false, error: { code: "x", message: "y" } }));
    const res = await sent;
    expect(res).not.toMatchObject({ code: "invalidRequest" });
  });

  it("prepared surface rejects prototype-polluted commands", () => {
    const feature = { type: "offset_curve", bodyId: "offset" } as never;
    const polluted = Object.create({ type: "line", id: "offset" });
    expect(matchesSurfacePreparationV2(feature as never, polluted)).toBe(false);
  });

  it("prepared surface rejects prototype-polluted features", () => {
    const command = { type: "line", id: "offset" };
    const pollutedFeature = Object.create({ type: "offset_curve", bodyId: "offset" });
    expect(matchesSurfacePreparationV2(pollutedFeature as never, command as never)).toBe(false);
  });

  it("prepared surface rejects non-finite curve points", () => {
    const points = [{ x: 0, y: 0, z: 0 }, { x: NaN, y: 1, z: 0 }];
    const feature = { type: "curve_points", bodyId: "c", mode: "controls", degree: 1, closed: false, points } as never;
    const command = { type: "nurbs_curve", id: "c", degree: 1, knots: [0, 0, 1, 1], controls: [[0, 0, 0, 1], [NaN, 1, 0, 1]], closed: false };
    expect(matchesSurfacePreparationV2(feature as never, command as never)).toBe(false);
  });

  it("prepared surface accepts null-safe (undefined command)", () => {
    const feature = { type: "offset_curve", bodyId: "offset" } as never;
    expect(matchesSurfacePreparationV2(feature as never, undefined)).toBe(false);
  });

  it("project pull rejects prototype-polluted curve", () => {
    const polluted = Object.create({ type: "line", id: "x" });
    expect(isProjectedCurveV2(polluted)).toBe(false);
  });

  it("project pull rejects commands with inherited type/id", () => {
    const polluted = Object.create({ type: "nurbs_curve", id: "x" });
    expect(isProjectedCurveV2(polluted)).toBe(false);
  });

  it("project pull preparedProjectionBatchV2 returns undefined for polluted command", () => {
    const polluted = Object.create({ type: "document_edit", edit: { kind: "create_on_layer_batch", edit: { layer: "L", objects: [] } } });
    expect(preparedProjectionBatchV2(polluted)).toBeUndefined();
  });

  it("project pull matchesProjectionPreparationV2 accepts prefix batch and rejects overflow/mismatch", () => {
    const batch = { layer: "L", objectIds: ["a", "b"] };
    const prefix = {
      type: "document_edit",
      edit: {
        kind: "create_on_layer_batch",
        edit: {
          layer: "L",
          objects: [
            { object_id: "a", geometry: { type: "line", id: "b:1" } },
          ],
        },
      },
    };
    const overflow = {
      type: "document_edit",
      edit: {
        kind: "create_on_layer_batch",
        edit: {
          layer: "L",
          objects: [
            { object_id: "a", geometry: { type: "line", id: "b:1" } },
            { object_id: "b", geometry: { type: "line", id: "b:2" } },
            { object_id: "c", geometry: { type: "line", id: "b:3" } },
          ],
        },
      },
    };
    const wrongOrder = {
      type: "document_edit",
      edit: {
        kind: "create_on_layer_batch",
        edit: {
          layer: "L",
          objects: [
            { object_id: "b", geometry: { type: "line", id: "b:1" } },
            { object_id: "a", geometry: { type: "line", id: "b:2" } },
          ],
        },
      },
    };
    const wrongLayer = {
      type: "document_edit",
      edit: {
        kind: "create_on_layer_batch",
        edit: {
          layer: "Other",
          objects: [
            { object_id: "a", geometry: { type: "line", id: "b:1" } },
          ],
        },
      },
    };
    expect(matchesProjectionPreparationV2("b", batch as never, prefix as never)).toBe(true);
    expect(matchesProjectionPreparationV2("b", batch as never, overflow as never)).toBe(false);
    expect(matchesProjectionPreparationV2("b", batch as never, wrongOrder as never)).toBe(false);
    expect(matchesProjectionPreparationV2("b", batch as never, wrongLayer as never)).toBe(false);
  });

  it("project pull matchesProjectionPreparationV2 accepts matching batch", () => {
    const batch = { layer: "L", objectIds: ["a", "b"] };
    const command = {
      type: "document_edit",
      edit: {
        kind: "create_on_layer_batch",
        edit: {
          layer: "L",
          objects: [
            { object_id: "a", geometry: { type: "line", id: "b:1" } },
            { object_id: "b", geometry: { type: "line", id: "b:2" } },
          ],
        },
      },
    };
    expect(matchesProjectionPreparationV2("b", batch as never, command as never)).toBe(true);
  });

  it("project pull single curve matches when id equals bodyId", () => {
    expect(matchesProjectionPreparationV2("body", undefined, { type: "line", id: "body" } as never)).toBe(true);
  });
});
