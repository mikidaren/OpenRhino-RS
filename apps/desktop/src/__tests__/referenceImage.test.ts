import { describe, expect, it } from "vitest";
import { deserializeOpenRhinoProject, serializeOpenRhinoProject } from "../core/projectIO";
import {
  firstVisibleReference, inspectReferenceImageBytes, sanitizeReferenceImages, type ReferenceImage,
} from "../core/referenceImage";

// Genuine 2 × 3 RGB PNG with no metadata or external dependencies.
const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAADCAIAAAA2iEnWAAAAFElEQVR4nGMU1MthYGBgYmBgQFAADKoAsb9Ufu8AAAAASUVORK5CYII=";
const ref: ReferenceImage = {
  id: "underlay-1", name: "总图参考", dataUrl: "data:image/png;base64," + PNG,
  mimeType: "image/png", pixelWidth: 2, pixelHeight: 3, origin: { x: 4, y: -7, z: 9 },
  width: 40, height: 60, plane: "front", opacity: 0.42, visible: false,
};

describe("reference-image document data", () => {
  it("round-trips embedded bytes, plane center, size and presentation through project v2", () => {
    const saved = serializeOpenRhinoProject({ name: "Reference test", referenceImages: [ref] });
    const opened = deserializeOpenRhinoProject(saved);
    expect(opened.ok && opened.project.referenceImages).toEqual([ref]);
    expect(opened.ok && opened.project.meshes).toEqual([]);
    const old = deserializeOpenRhinoProject(serializeOpenRhinoProject({}));
    expect(old.ok && old.project.referenceImages).toBeUndefined();
  });

  it("retains a survey-coordinate center when saving and reopening", () => {
    const survey = { ...ref, origin: { x: 2_800_000, y: -4_500_000, z: 7 } };
    const saved = serializeOpenRhinoProject({ referenceImages: [survey] });
    const reopened = deserializeOpenRhinoProject(saved);
    expect(reopened.ok && reopened.project.referenceImages).toEqual([survey]);
  });

  it("rejects external or malformed raster values and duplicate IDs", () => {
    expect(sanitizeReferenceImages([
      ref,
      { ...ref, id: "remote", dataUrl: "https://example.invalid/image.png" },
      { ...ref, id: "mismatch", dataUrl: ref.dataUrl.replace("image/png", "image/jpeg") },
      { ...ref, id: "data-mismatch", pixelWidth: 3 },
      { ...ref, id: "plane", plane: "perspective" },
      { ...ref, id: "origin", origin: { x: Infinity, y: 0, z: 0 } },
      ref,
    ])).toEqual([ref]);
  });

  it("reads real dimensions and rejects both truncation and oversized raster headers", () => {
    const bytes = Uint8Array.from(atob(PNG), (c) => c.charCodeAt(0));
    expect(inspectReferenceImageBytes(bytes)).toEqual({ mimeType: "image/png", width: 2, height: 3 });
    expect(inspectReferenceImageBytes(bytes.subarray(0, -1))).toBeNull();
    new DataView(bytes.buffer).setUint32(16, 8193);
    expect(inspectReferenceImageBytes(bytes)).toBeNull();
  });
});

it("reopens on the first drawable reference rather than a transparent sheet on another plane", () => {
  const transparent = { ...ref, visible: true, opacity: 0 };
  const plan = { ...ref, id: "plan", plane: "top" as const, visible: true };
  const saved = serializeOpenRhinoProject({ referenceImages: [transparent, plan] });
  const opened = deserializeOpenRhinoProject(saved);
  if (!opened.ok) throw new Error("Expected a valid project");
  expect(firstVisibleReference(opened.project.referenceImages!)).toEqual(plan);
  expect(firstVisibleReference([transparent, ref])).toBeUndefined();
});
