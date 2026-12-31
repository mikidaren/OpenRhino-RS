import { parseModelLength, type MeasurementUnit } from "../core/measurement";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { ExactSolidFeatureHitV2 } from "./exactSolidBatchToolV2";
import type { KernelRenderCacheV2 } from "./kernelReadProjectionV2";

export type ExactFaceCommandNameV2 =
  | "Inset"
  | "ExtractSrf"
  | "MoveFace"
  | "RotateFace"
  | "OffsetSrf"
  | "ExtrudeSrf";

const FACE_COMMAND_NAMES = new Set<ExactFaceCommandNameV2>([
  "Inset",
  "ExtractSrf",
  "MoveFace",
  "RotateFace",
  "OffsetSrf",
  "ExtrudeSrf",
]);

export function isExactFaceCommandV2(name: string): name is ExactFaceCommandNameV2 {
  return FACE_COMMAND_NAMES.has(name as ExactFaceCommandNameV2);
}

export interface ExactFaceFrameV2 {
  center: [number, number, number];
  normal: [number, number, number];
  tangent?: [number, number, number];
}

export type ExactFaceCommandPortsV2 = {
  current(): ExactAuthoringLeaseV2 | undefined;
  selected(): readonly ExactSolidFeatureHitV2[];
  owns(hit: ExactSolidFeatureHitV2): boolean;
  publish(hits: readonly ExactSolidFeatureHitV2[]): boolean;
  readCache(bodyId: string): KernelRenderCacheV2 | undefined;
  readFaceFrame(bodyId: string, faceId: string): ExactFaceFrameV2 | undefined;
  readLayerFor(bodyId: string): { authored: boolean; layer: string | null };
  retainSelection(): () => void;
  execute(
    lease: ExactAuthoringLeaseV2,
    command: Readonly<Record<string, unknown>>,
  ): Promise<{ kind: string; code?: string; message?: string }>;
  mode(phase: "body" | "face" | "adjust" | undefined): void;
  report(level: "info" | "result" | "error", message: string): void;
  mintId(prefix: string): string;
  mintObjectId(): string;
};

type Mode = "add" | "remove" | "replace" | "toggle";
type Phase = "body" | "face" | "adjust";
type XYZ = { x: number; y: number; z: number };

const DEFAULT_INSET_DISTANCE = 0.2;
const DEFAULT_OFFSET_DISTANCE = 0.5;
const DEFAULT_EXTRUDE_DISTANCE = 1.0;
const DEFAULT_ROTATE_DEGREES = 15;

const hitKey = (h: ExactSolidFeatureHitV2) =>
  JSON.stringify([
    h.intent,
    h.pick.bodyId,
    h.intent === "body" ? "" : h.pick.kind,
    h.intent === "body" ? "" : h.pick.id,
  ]);

const vecObj = ([x, y, z]: readonly [number, number, number]): XYZ => ({ x, y, z });

const isPlanarSheet = (cache: KernelRenderCacheV2 | undefined) =>
  (cache as (KernelRenderCacheV2 & { planarSheet?: boolean }) | undefined)?.planarSheet === true;

function parseVector3(raw: string, units: MeasurementUnit): [number, number, number] | undefined {
  const parts = raw.split(",").map((s) => s.trim());
  if (parts.length !== 3) return undefined;
  const nums = parts.map((p) => parseModelLength(p, units));
  if (nums.some((n) => n === null || !Number.isFinite(n))) return undefined;
  return [nums[0]!, nums[1]!, nums[2]!];
}

function parseUnitAxis(raw: string): [number, number, number] | undefined {
  const upper = raw.trim().toUpperCase();
  if (upper === "X") return [1, 0, 0];
  if (upper === "Y") return [0, 1, 0];
  if (upper === "Z") return [0, 0, 1];
  const parts = raw.split(",").map((s) => Number(s.trim()));
  if (parts.length !== 3 || parts.some((n) => !Number.isFinite(n))) return undefined;
  const len = Math.hypot(parts[0]!, parts[1]!, parts[2]!);
  if (!(len > 1e-12)) return undefined;
  return [parts[0]! / len, parts[1]! / len, parts[2]! / len];
}

function parseScalar(raw: string): number | undefined {
  const text = raw.trim();
  if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(text)) return undefined;
  const n = Number(text);
  return Number.isFinite(n) ? n : undefined;
}

function parseBool(raw: string): boolean | undefined {
  const v = raw.trim().toLowerCase();
  if (v === "yes" || v === "true" || v === "1") return true;
  if (v === "no" || v === "false" || v === "0") return false;
  return undefined;
}

function estimateFaceHalfMinSpan(
  cache: KernelRenderCacheV2 | undefined,
  faceId: string,
): number | undefined {
  if (!cache) return undefined;
  let minX = Infinity, maxX = -Infinity;
  let minY = Infinity, maxY = -Infinity;
  let minZ = Infinity, maxZ = -Infinity;
  let found = false;
  for (let i = 0; i < cache.triangleFaceIds.length; i++) {
    if (cache.triangleFaceIds[i] !== faceId) continue;
    for (let k = 0; k < 3; k++) {
      const idx = cache.indices[i * 3 + k];
      const pt = cache.positions[idx];
      if (!pt) continue;
      found = true;
      if (pt[0] < minX) minX = pt[0];
      if (pt[0] > maxX) maxX = pt[0];
      if (pt[1] < minY) minY = pt[1];
      if (pt[1] > maxY) maxY = pt[1];
      if (pt[2] < minZ) minZ = pt[2];
      if (pt[2] > maxZ) maxZ = pt[2];
    }
  }
  if (!found) return undefined;
  const spans = [maxX - minX, maxY - minY, maxZ - minZ].filter((s) => s > 1e-6);
  if (spans.length < 2) return undefined;
  spans.sort((a, b) => a - b);
  return spans[0]! * 0.5;
}

interface ParsedInput {
  distance?: number;
  delta?: [number, number, number];
  angleDeg?: number;
  axis?: [number, number, number];
  pivot?: [number, number, number];
  solid?: boolean;
  copy?: boolean;
}

function parseCommandInput(
  name: ExactFaceCommandNameV2,
  raw: string,
  units: MeasurementUnit,
): ParsedInput | { error: string } {
  const s = raw.trim();
  if (!s) return {};
  const result: ParsedInput = {};
  const rawTokens = s.match(/(?:[^\s=]+\s*=\s*[^\s]+|\S+)/g) ?? [];
  const tokens: string[] = [];
  for (let i = 0; i < rawTokens.length; i++) {
    const tok = rawTokens[i]!;
    const next = rawTokens[i + 1];
    if (next && /^(?:mm|cm|m|ft|in)$/i.test(next) && /[0-9.]$/.test(tok)) {
      tokens.push(`${tok}${next}`);
      i++;
    } else {
      tokens.push(tok);
    }
  }

  for (const token of tokens) {
    const kv = /^_?([a-z]+)\s*=\s*(.+)$/i.exec(token);
    if (kv) {
      const key = kv[1]!.toLowerCase();
      const val = kv[2]!.trim();
      if (key === "distance" || key === "d" || key === "dist") {
        const len = parseModelLength(val, units);
        if (len === null || !Number.isFinite(len)) {
          return { error: `${name}: enter a valid distance (e.g. 0.5 or 500mm).` };
        }
        result.distance = len;
      } else if (key === "delta" || key === "vector") {
        const vec = parseVector3(val, units);
        if (!vec) {
          return { error: `${name}: enter a 3D vector as x,y,z (e.g. 1,0,2).` };
        }
        result.delta = vec;
      } else if (key === "angle" || key === "a" || key === "deg") {
        const deg = parseScalar(val);
        if (deg === undefined) {
          return { error: `${name}: enter an angle in degrees (e.g. 15 or -30).` };
        }
        result.angleDeg = deg;
      } else if (key === "axis") {
        const ax = parseUnitAxis(val);
        if (!ax) {
          return { error: `${name}: Axis must be X, Y, Z, or x,y,z.` };
        }
        result.axis = ax;
      } else if (key === "pivot") {
        const pv = parseVector3(val, units);
        if (!pv) {
          return { error: `${name}: Pivot must be x,y,z.` };
        }
        result.pivot = pv;
      } else if (key === "solid") {
        const b = parseBool(val);
        if (b === undefined) return { error: `${name}: Solid must be Yes or No.` };
        result.solid = b;
      } else if (key === "copy") {
        const b = parseBool(val);
        if (b === undefined) return { error: `${name}: Copy must be Yes or No.` };
        result.copy = b;
      } else {
        return { error: `${name}: unknown option "${kv[1]}".` };
      }
      continue;
    }

    if (name === "RotateFace") {
      const deg = parseScalar(token);
      if (deg === undefined) {
        return { error: "RotateFace: enter angle in degrees (e.g. 15, -30, or Angle=45 Axis=X)." };
      }
      result.angleDeg = deg;
    } else if (token.includes(",")) {
      const vec = parseVector3(token, units);
      if (!vec) {
        return { error: `${name}: enter a valid vector (e.g. 1,0,2) or distance (e.g. 0.5).` };
      }
      result.delta = vec;
    } else if (/^_?copy$/i.test(token)) {
      result.copy = true;
    } else if (/^_?solid$/i.test(token)) {
      result.solid = true;
    } else {
      const len = parseModelLength(token, units);
      if (len === null || !Number.isFinite(len)) {
        return { error: `${name}: enter a valid distance (e.g. 0.5 or 500mm).` };
      }
      result.distance = len;
    }
  }
  return result;
}

function acceptsHit(
  name: ExactFaceCommandNameV2,
  hit: ExactSolidFeatureHitV2,
  readCache: (bodyId: string) => KernelRenderCacheV2 | undefined,
): boolean {
  if (name === "OffsetSrf") {
    return hit.intent === "body" || hit.pick.kind === "face";
  }
  if (name === "ExtrudeSrf") {
    if (hit.intent === "subObject") return hit.pick.kind === "face";
    return isPlanarSheet(readCache(hit.pick.bodyId));
  }
  return hit.intent === "subObject" && hit.pick.kind === "face";
}

function defaultPhase(name: ExactFaceCommandNameV2): Phase {
  return name === "OffsetSrf" || name === "ExtrudeSrf" ? "face" : "face";
}

function selectionPrompt(name: ExactFaceCommandNameV2, count: number): string {
  switch (name) {
    case "Inset":
      return `Inset: select a face (${count} selected), then press Enter.`;
    case "ExtractSrf":
      return `ExtractSrf: select face(s) to extract (${count} selected), then press Enter.`;
    case "MoveFace":
      return `MoveFace: select face(s) to move (${count} selected), then press Enter.`;
    case "RotateFace":
      return `RotateFace: select a face to rotate (${count} selected), then press Enter.`;
    case "OffsetSrf":
      return `OffsetSrf: select face(s) or a solid/sheet (${count} selected), then press Enter.`;
    case "ExtrudeSrf":
      return `ExtrudeSrf: select face(s) or a planar sheet (${count} selected), then press Enter.`;
  }
}

function parameterPrompt(name: ExactFaceCommandNameV2): string {
  switch (name) {
    case "Inset":
      return `Inset: enter positive distance (e.g. 0.2 or 200mm), or press Enter for default ${DEFAULT_INSET_DISTANCE}m:`;
    case "MoveFace":
      return "MoveFace: enter signed distance (e.g. 1 or -0.5) or 3D vector (e.g. 1,0,2):";
    case "RotateFace":
      return `RotateFace: enter angle in degrees (e.g. 15 or Angle=30 Axis=X), or press Enter for ${DEFAULT_ROTATE_DEGREES}°:`;
    case "OffsetSrf":
      return `OffsetSrf: enter signed distance (e.g. 0.5, -200mm, or 0.5 Solid=Yes), or press Enter for ${DEFAULT_OFFSET_DISTANCE}m:`;
    case "ExtrudeSrf":
      return `ExtrudeSrf: enter signed distance (e.g. 1, -0.5) or 3D vector (e.g. 0,0,2), or press Enter for ${DEFAULT_EXTRUDE_DISTANCE}m:`;
    case "ExtractSrf":
      return "ExtractSrf: press Enter to extract selected face(s).";
  }
}

interface Draft {
  name: ExactFaceCommandNameV2;
  units: MeasurementUnit;
  lease: ExactAuthoringLeaseV2;
  allow: () => boolean;
  hits: ExactSolidFeatureHitV2[];
  phase: Phase;
  parsed: ParsedInput;
  busy: boolean;
}

export function createExactFaceCommandToolV2(ports: ExactFaceCommandPortsV2) {
  let draft: Draft | undefined;

  const isLive = (d: Draft) => {
    if (draft !== d || !d.allow()) return false;
    const cur = ports.current();
    return !!cur && cur.documentId === d.lease.documentId && cur.revision === d.lease.revision;
  };

  function close(announce = false): boolean {
    const d = draft;
    if (!d) return false;
    draft = undefined;
    ports.mode(undefined);
    if (announce) ports.report("info", `${d.name}: cancelled.`);
    return true;
  }

  function hasInlineValue(name: ExactFaceCommandNameV2, parsed: ParsedInput): boolean {
    if (name === "ExtractSrf") return true;
    if (name === "RotateFace") return parsed.angleDeg !== undefined;
    return parsed.distance !== undefined || parsed.delta !== undefined;
  }

  function buildCommands(
    d: Draft,
  ): Array<{ command: Readonly<Record<string, unknown>>; label: string }> | { error: string } {
    const { name, hits, parsed } = d;
    if (!hits.length) return { error: `${name}: select a target first.` };
    const out: Array<{ command: Readonly<Record<string, unknown>>; label: string }> = [];

    for (const hit of hits) {
      const bodyId = hit.pick.bodyId;
      const cache = ports.readCache(bodyId);
      const { authored, layer } = ports.readLayerFor(bodyId);

      if (name === "Inset") {
        if (hit.intent !== "subObject" || hit.pick.kind !== "face") {
          return { error: "Inset: select a planar face." };
        }
        const halfSpan = estimateFaceHalfMinSpan(cache, hit.pick.id);
        let dist = parsed.distance ?? DEFAULT_INSET_DISTANCE;
        if (!(dist > 0)) {
          return { error: "Inset: enter a positive distance (e.g. 0.2 or 200mm)." };
        }
        if (halfSpan !== undefined && dist >= halfSpan * 0.99) {
          dist = Math.max(1e-4, halfSpan * 0.45);
          ports.report(
            "info",
            `Inset: distance clamped smoothly to ${dist.toFixed(4)}m to stay inside the face.`,
          );
        }
        out.push({
          label: "face",
          command: {
            type: "inset_face",
            target: { body: bodyId, face: hit.pick.id },
            distance: dist,
            new_face: ports.mintId("inset"),
          },
        });
      } else if (name === "ExtractSrf") {
        if (hit.intent !== "subObject" || hit.pick.kind !== "face") {
          return { error: "ExtractSrf: select one or more faces." };
        }
        const cmd: Record<string, unknown> = {
          type: "extract_subobject",
          source: { kind: "face", body: bodyId, face: hit.pick.id },
          output_id: ports.mintId("sheet"),
          world_displacement: { x: 0, y: 0, z: 0 },
        };
        if (authored && layer) {
          cmd.layer = layer;
          cmd.object_id = ports.mintObjectId();
        }
        out.push({ label: "face", command: cmd });
      } else if (name === "MoveFace") {
        if (hit.intent !== "subObject" || hit.pick.kind !== "face") {
          return { error: "MoveFace: select a face." };
        }
        if (parsed.delta) {
          const [x, y, z] = parsed.delta;
          if (Math.hypot(x, y, z) <= 1e-12) {
            return { error: "MoveFace: enter a nonzero distance or vector." };
          }
          out.push({
            label: "face",
            command: {
              type: "transform_subobject",
              target: { kind: "face", body: bodyId, face: hit.pick.id },
              transform: {
                kind: "move",
                world_displacement: { x, y, z },
              },
            },
          });
        } else {
          const dist = parsed.distance;
          if (dist === undefined || dist === 0) {
            return { error: "MoveFace: enter a nonzero signed distance (e.g. 1 or -0.5) or x,y,z." };
          }
          out.push({
            label: "face",
            command: {
              type: "push_pull",
              target: { body: bodyId, face: hit.pick.id },
              signed_distance: dist,
            },
          });
        }
      } else if (name === "RotateFace") {
        if (hit.intent !== "subObject" || hit.pick.kind !== "face") {
          return { error: "RotateFace: select a face." };
        }
        const angleDeg = parsed.angleDeg ?? DEFAULT_ROTATE_DEGREES;
        if (angleDeg === 0) {
          return { error: "RotateFace: enter a nonzero angle in degrees (e.g. 15 or -30)." };
        }
        const frame = ports.readFaceFrame(bodyId, hit.pick.id);
        const pivot = parsed.pivot ?? frame?.center ?? [0, 0, 0];
        const axis = parsed.axis ?? frame?.tangent ?? [0, 0, 1];
        out.push({
          label: "face",
          command: {
            type: "transform_subobject",
            target: { kind: "face", body: bodyId, face: hit.pick.id },
            transform: {
              kind: "rotate_angle",
              world_pivot: vecObj(pivot),
              world_axis: vecObj(axis),
              radians: (angleDeg * Math.PI) / 180,
            },
          },
        });
      } else if (name === "OffsetSrf") {
        const dist = parsed.distance ?? DEFAULT_OFFSET_DISTANCE;
        if (dist === 0) {
          return { error: "OffsetSrf: enter a nonzero signed distance (e.g. 0.5 or -200mm)." };
        }
        if (hit.intent === "subObject" && hit.pick.kind === "face") {
          out.push({
            label: "face",
            command: {
              type: "offset_face",
              target: { body: bodyId, face: hit.pick.id },
              signed_distance: dist,
            },
          });
        } else if (isPlanarSheet(cache)) {
          const firstFaceId = cache?.triangleFaceIds[0];
          if (!firstFaceId) return { error: "OffsetSrf: sheet has no editable face." };
          const frame = ports.readFaceFrame(bodyId, firstFaceId);
          const n = frame?.normal ?? [0, 0, 1];
          const disp = { x: n[0] * dist, y: n[1] * dist, z: n[2] * dist };
          if (parsed.solid) {
            out.push({
              label: "sheet",
              command: {
                type: "extrude_sources_batch",
                world_displacement: disp,
                layer: authored ? layer : null,
                sources: [
                  {
                    source: { kind: "sheet", body: bodyId },
                    entity_id: ports.mintId("body"),
                    object_id: authored ? ports.mintObjectId() : null,
                  },
                ],
              },
            });
          } else {
            const cmd: Record<string, unknown> = {
              type: "extract_subobject",
              source: { kind: "face", body: bodyId, face: firstFaceId },
              output_id: ports.mintId("sheet"),
              world_displacement: disp,
            };
            if (authored && layer) {
              cmd.layer = layer;
              cmd.object_id = ports.mintObjectId();
            }
            out.push({ label: "sheet", command: cmd });
          }
        } else {
          out.push({
            label: "solid",
            command: {
              type: "offset_solid",
              body: bodyId,
              signed_distance: dist,
            },
          });
        }
      } else if (name === "ExtrudeSrf") {
        if (hit.intent === "body") {
          if (!isPlanarSheet(cache)) {
            return { error: "ExtrudeSrf: select a planar open surface or a solid face." };
          }
          let disp: XYZ;
          if (parsed.delta) {
            const [x, y, z] = parsed.delta;
            if (Math.hypot(x, y, z) <= 1e-12) {
              return { error: "ExtrudeSrf: enter a nonzero distance or vector." };
            }
            disp = { x, y, z };
          } else {
            const dist = parsed.distance ?? DEFAULT_EXTRUDE_DISTANCE;
            if (dist === 0) {
              return { error: "ExtrudeSrf: enter a nonzero signed distance (e.g. 1 or -0.5)." };
            }
            const firstFaceId = cache?.triangleFaceIds[0];
            const frame = firstFaceId ? ports.readFaceFrame(bodyId, firstFaceId) : undefined;
            const n = frame?.normal ?? [0, 0, 1];
            disp = { x: n[0] * dist, y: n[1] * dist, z: n[2] * dist };
          }
          out.push({
            label: "sheet",
            command: {
              type: "extrude_sources_batch",
              world_displacement: disp,
              layer: authored ? layer : null,
              sources: [
                {
                  source: { kind: "sheet", body: bodyId },
                  entity_id: ports.mintId("body"),
                  object_id: authored ? ports.mintObjectId() : null,
                },
              ],
            },
          });
        } else if (hit.pick.kind === "face") {
          let dist = parsed.distance;
          if (dist === undefined && parsed.delta) {
            const frame = ports.readFaceFrame(bodyId, hit.pick.id);
            if (!frame) {
              return { error: "ExtrudeSrf: solid face extrusion takes a signed distance (e.g. 1 or -0.5); 3D vector Delta applies to open planar sheets." };
            }
            const [dx, dy, dz] = parsed.delta;
            const [nx, ny, nz] = frame.normal;
            dist = dx * nx + dy * ny + dz * nz;
          }
          dist ??= DEFAULT_EXTRUDE_DISTANCE;
          if (dist === 0) {
            return { error: "ExtrudeSrf: enter a nonzero signed distance (e.g. 1 or -0.5)." };
          }
          out.push({
            label: "face",
            command: {
              type: "push_pull_with_mode",
              target: { body: bodyId, face: hit.pick.id },
              signed_distance: dist,
              mode: "extrude",
            },
          });
        } else {
          return { error: "ExtrudeSrf: select a planar open surface or a face." };
        }
      }
    }
    return out;
  }

  async function executeDraft(d: Draft): Promise<boolean> {
    if (d.busy) return true;
    const plan = buildCommands(d);
    if ("error" in plan) {
      ports.report("info", plan.error);
      return true;
    }
    d.busy = true;
    const name = d.name;
    let applied = 0;
    try {
      for (const item of plan) {
        const lease = ports.current();
        if (!lease || !d.allow()) {
          ports.report("error", `${name}: document changed; stopped after ${applied} edit(s).`);
          return true;
        }
        const retain = name === "ExtractSrf" || name === "OffsetSrf" ? undefined : ports.retainSelection();
        const res = await ports.execute(lease, item.command);
        if (res.kind !== "published") {
          retain?.();
          ports.report(
            "error",
            `${name}: ${res.message ?? res.code ?? "operation not confirmed"}.`,
          );
          return true;
        }
        applied++;
      }
      ports.report(
        "result",
        `${name}: ${applied} ${plan[0]!.label}${applied === 1 ? "" : "s"} updated.`,
      );
      if (draft === d) {
        draft = undefined;
        ports.mode(undefined);
      }
      return true;
    } catch {
      ports.report("error", `${name}: could not confirm exact edit.`);
      return true;
    }
  }

  return {
    start(name: string, raw: string, units: MeasurementUnit, allow = () => true): boolean {
      if (!isExactFaceCommandV2(name)) return false;
      close(false);
      const lease = ports.current();
      if (!lease || !allow()) {
        ports.report("info", `${name}: open a native document and select editable geometry.`);
        return true;
      }
      const parsed = parseCommandInput(name, raw, units);
      if ("error" in parsed) {
        ports.report("info", parsed.error);
        return true;
      }
      const pre = [
        ...new Map(
          ports
            .selected()
            .filter((h) => ports.owns(h) && acceptsHit(name, h, ports.readCache))
            .map((h) => [hitKey(h), h]),
        ).values(),
      ];
      if (pre.length && !ports.publish(pre)) {
        ports.report("info", `${name}: selection changed; select targets again.`);
        return true;
      }
      const d: Draft = (draft = {
        name,
        units,
        lease,
        allow,
        hits: pre,
        phase: pre.length ? "adjust" : defaultPhase(name),
        parsed,
        busy: false,
      });
      ports.mode(d.phase);
      if (pre.length && hasInlineValue(name, parsed)) {
        void executeDraft(d);
        return true;
      }
      ports.report("info", pre.length ? parameterPrompt(name) : selectionPrompt(name, 0));
      return true;
    },

    active: () => !!draft,
    picking: () => !!draft && draft.phase !== "adjust",
    wantsFaces: () => draft?.phase === "face",
    exclusiveFaces: () => draft?.phase === "face" && draft.name !== "OffsetSrf" && draft.name !== "ExtrudeSrf",

    pick(hits: readonly ExactSolidFeatureHitV2[], mode: Mode): boolean {
      const d = draft;
      if (!d) return false;
      if (!isLive(d)) {
        close(false);
        ports.report("info", `${d.name}: document changed; select targets again.`);
        return true;
      }
      if (d.busy || d.phase === "adjust") return true;
      const valid = hits.filter(
        (h) => ports.owns(h) && acceptsHit(d.name, h, ports.readCache),
      );
      if (!valid.length) {
        ports.report("info", selectionPrompt(d.name, d.hits.length));
        return true;
      }
      const next = new Map(
        (mode === "replace" ? [] : d.hits).map((h) => [hitKey(h), h]),
      );
      for (const hit of valid) {
        const key = hitKey(hit);
        if (mode === "remove" || (mode === "toggle" && next.has(key))) {
          next.delete(key);
        } else if (!next.has(key)) {
          next.set(key, hit);
        }
      }
      const selected = [...next.values()];
      if (ports.publish(selected)) {
        d.hits = selected;
        ports.report("info", selectionPrompt(d.name, d.hits.length));
      }
      return true;
    },

    text(raw: string): boolean {
      const d = draft;
      if (!d) return false;
      if (!isLive(d)) {
        close(false);
        ports.report("info", `${d.name}: document changed; select targets again.`);
        return true;
      }
      if (d.busy) return true;
      if (!raw.trim()) {
        if (!d.hits.length) {
          ports.report("info", selectionPrompt(d.name, 0));
          return true;
        }
        void executeDraft(d);
        return true;
      }
      const next = parseCommandInput(d.name, raw, d.units);
      if ("error" in next) {
        ports.report("info", next.error);
        return true;
      }
      d.parsed = { ...d.parsed, ...next };
      if (!d.hits.length) {
        ports.report("info", selectionPrompt(d.name, 0));
        return true;
      }
      void executeDraft(d);
      return true;
    },

    finish(): boolean {
      const d = draft;
      if (!d) return false;
      if (!isLive(d)) {
        close(false);
        ports.report("info", `${d.name}: document changed; select targets again.`);
        return true;
      }
      if (d.busy) return true;
      if (!d.hits.length) {
        ports.report("info", selectionPrompt(d.name, 0));
        return true;
      }
      if (d.phase !== "adjust" && !hasInlineValue(d.name, d.parsed)) {
        d.phase = "adjust";
        ports.mode("adjust");
        ports.report("info", parameterPrompt(d.name));
        return true;
      }
      void executeDraft(d);
      return true;
    },

    cancel: close,

    invalidate() {
      if (draft && !draft.busy && !isLive(draft)) close(false);
    },
  };
}
