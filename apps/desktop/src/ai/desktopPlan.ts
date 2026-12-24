/// <reference types="vite/types/importMeta.d.ts" />
// Only a locally staged, build-time asset can be loaded. No provider, port,
// document, selection, command interpreter or user-supplied module URL.
type Init = () => Promise<WebAssembly.Instance>;
const assets = import.meta.glob<Init>("./generated/desktop_plan.wasm", {query:"?init", import:"default"});
const load = Object.values(assets)[0];
export const hasDesktopPlan = Boolean(load);
let instance: Promise<WebAssembly.Instance> | undefined;
const limit = 16 * 1024;

type Packet = Record<string, unknown>;
function object(value:unknown):Packet {
  if (!value || typeof value !== "object" || Array.isArray(value)) throw Error("Invalid planning packet");
  return value as Packet;
}
function vector(value:unknown) {
  if (!Array.isArray(value) || value.length !== 3 || !value.every(Number.isFinite)) throw Error("Invalid vector");
  return "[" + value.join(", ") + "] mm";
}

// Return display text only. Never produce a script, action, or host lease.
export function reviewText(raw:unknown, id:string, zh:boolean):string {
  const result = object(raw), ask = object(result.ask), outcome = object(ask.outcome);
  if (result.schema !== "tomoai.desktop-plan-result/1" || result.request_id !== id ||
      result.correlation_only_not_authority !== true || result.execution_authorized !== false ||
      result.native_preview_present !== false || result.host_binding_present !== false ||
      result.actual_geometry_generated !== false || ask.writeAttempted !== false ||
      ask.hostCalls !== 0 || ask.modelCalls !== 0 || ask.networkCalls !== 0) throw Error("Unexpected planning authority");
  if (outcome.kind === "local_proposal") {
    const outer = object(outcome.intent);
    if (outer.operation === "simple_box" && result.handoff === "single_box_requires_native_host_admission" &&
        outcome.availability === "host_admission_required") {
      const dims = [outer.width_m,outer.depth_m,outer.height_m];
      if (dims.every(v => typeof v === "number" && Number.isFinite(v) && v>0))
        return (zh ? "长方体 · 宽 × 深 × 高 " : "Box · W × D × H ") + dims.join(" × ") + " m";
      throw Error("Invalid dimensions");
    }
    if (result.handoff !== "other_local_intent_host_binding_not_this_contract") throw Error("Unexpected handoff");
    if (outer.operation === "move_opening" && outcome.availability === "opening_host_unsupported")
      return zh ? "当前宿主不支持精确移动已有窗洞。" : "Moving an existing opening is unsupported.";
    const intent = object(outer.intent);
    if (intent.schema !== "tomoai.intent/1" || intent.frame !== "world" || intent.source !== "single_selected_body" ||
        intent.operation !== outer.operation || outcome.availability !== "host_admission_required")
      throw Error("Unexpected local intent");
    if (outer.operation === "move") return (zh ? "世界坐标位移 " : "World displacement ") + vector(intent.delta_mm);
    const count = intent.total_including_source;
    if (outer.operation === "array_linear" && typeof count === "number" && Number.isSafeInteger(count) && count >= 2)
      return (zh ? "阵列 · 世界坐标步长 " : "Array · world step ") + vector(intent.step_mm) +
        (zh ? "，含原件共 " + count + " 个，新增 " + (count-1) + " 个。" : " · " + count + " total, " + (count-1) + " new.");
    throw Error("Unsupported proposal");
  }
  if (outcome.kind === "goal_intake" && result.handoff === "goal_workflow_planning_only") {
    const {gaps} = object(outcome.workflow);
    if (!Array.isArray(gaps)) throw Error("Missing evidence review");
    return zh ? "已识别设计目标。请核对来源和授权，待补证据 " + gaps.length + " 项。"
      : "Check sources and permissions. Evidence gaps: " + gaps.length + ".";
  }
  const labels = new Map([
    ["local_clarify","Please supply the missing parameters."], ["goal_clarify","Please specify the goal and source."],
    ["focus_question","Please choose a single operation."], ["refuse","Request refused."],
    ["unrecognized","Request not recognized."], ["concept_draft_intake","Concept request received."],
  ]);
  if (result.handoff === "review_or_clarification_only" && typeof outcome.kind === "string" &&
      labels.has(outcome.kind) && typeof outcome.message === "string" && outcome.message.trim())
    return zh ? outcome.message : labels.get(outcome.kind)!;
  throw Error("Unknown review result");
}

export function runReview(wasm:WebAssembly.Instance, input:string, id:string, zh:boolean):string {
  const {memory,tomoai_buffer_v1:buffer,tomoai_review_v1:review} = wasm.exports;
  if (!(memory instanceof WebAssembly.Memory) || typeof buffer !== "function" || typeof review !== "function")
    throw Error("Incompatible planner");
  const encoder = new TextEncoder();
  if (!input.trim() || encoder.encode(input).length > 4096) throw Error("Invalid input");
  const packet = encoder.encode(JSON.stringify({schema:"tomoai.desktop-plan/1", request_id:id, input}));
  if (packet.length > limit) throw Error("Request too large");
  const offset = buffer();
  new Uint8Array(memory.buffer,offset,packet.length).set(packet);
  const length = review(packet.length);
  if (!Number.isInteger(length) || length <= 0 || length > limit) throw Error("Review failed");
  const data = new Uint8Array(memory.buffer,offset,length);
  try {
    return reviewText(JSON.parse(new TextDecoder("utf-8", {fatal:true}).decode(data)),id,zh);
  } finally {
    data.fill(0);
  }
}

export async function desktopReview(input:string, id:string, zh:boolean) {
  if (!load) throw Error("Planner not packaged");
  instance ??= load().then(init => init()).catch(error => { instance = undefined; throw error; });
  return runReview(await instance,input,id,zh);
}
