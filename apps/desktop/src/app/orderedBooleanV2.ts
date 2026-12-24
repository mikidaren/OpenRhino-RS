import type {M2Command,M2PickMode,M2Tool,M2ToolPorts} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";

export type OrderedBooleanNameV2 = "BooleanUnion" | "BooleanDifference" | "BooleanIntersection" | "BooleanSplit";

type Stage = "first" | "second";
type Operation = "union" | "difference" | "intersection";
type Draft = {
  name: OrderedBooleanNameV2; lease: ExactAuthoringLeaseV2; allow: () => boolean;
  step: Stage; first?: EditHit; second?: EditHit; busy: boolean; many?: boolean;
};

const names = new Set<string>(["BooleanUnion", "BooleanDifference", "BooleanIntersection", "BooleanSplit"]);
const operations: Partial<Record<OrderedBooleanNameV2, Operation>> = {
  BooleanUnion: "union", BooleanDifference: "difference", BooleanIntersection: "intersection",
};

export function isOrderedBooleanNameV2(name: string): name is OrderedBooleanNameV2 {
  return names.has(name);
}

function buildCommand(name: OrderedBooleanNameV2, first: string, second: string, mint: () => string): M2Command {
  if (name === "BooleanSplit") return {type: "split_solid", body: first, cutter: second, inside_body: mint()};
  return {type: "boolean", operation: operations[name]!, left: first, right: second};
}

function prompt(name: OrderedBooleanNameV2, step: Stage): string {
  if (step === "first") {
    if (name === "BooleanDifference") return "BooleanDifference: select the base solid to subtract FROM, then press Enter.";
    if (name === "BooleanSplit") return "BooleanSplit: select the target solid to split, then press Enter.";
    return `${name}: select the first solid, then press Enter.`;
  }
  if (name === "BooleanDifference") return "BooleanDifference: select the cutting solid to subtract, then press Enter.";
  if (name === "BooleanSplit") return "BooleanSplit: select the cutting solid, then press Enter.";
  return `${name}: select the second solid, then press Enter.`;
}

export function createOrderedBooleanV2(p: M2ToolPorts): M2Tool {
  let d: Draft | undefined;
  const live = (s: Draft) => d === s && s.allow() &&
    p.current()?.documentId === s.lease.documentId && p.current()?.revision === s.lease.revision &&
    (!s.first || s.first.owns()) && (!s.second || s.second.owns());
  const say = (s: Draft) => p.report("info", prompt(s.name, s.step));
  function cancel(announce = true) {
    const s = d;
    if (!s) return false;
    d = undefined;
    if (announce) p.report("info", `${s.name}: cancelled.`);
    return true;
  }
  async function commit(s: Draft) {
    s.busy = true;
    const cmd = buildCommand(s.name, s.first!.id, s.second!.id, p.mint);
    try {
      const r = await p.execute(s.lease, cmd);
      if (d !== s) return;
      if (r.kind === "published") {
        p.clear();
        cancel(false);
        p.report("result", `${s.name}: exact edit committed.`);
      } else {
        cancel(false);
        p.report("error", `${s.name}: ${r.message ?? r.code ?? r.kind}.`);
      }
    } catch {
      if (d === s) {
        cancel(false);
        p.report("error", `${s.name}: edit not confirmed.`);
      }
    }
  }
  function pick(hit: EditHit) {
    const s = d;
    if (!s) return false;
    if (s.busy || !live(s)) return true;
    if (hit.kind !== "body" || !hit.owns()) {
      p.report("info", `${s.name}: select a whole exact solid.`);
      return true;
    }
    if (s.step === "first") {
      s.first = hit;
      p.report("info", `${s.name}: first solid selected (${hit.id}). Press Enter to pick the second solid.`);
      return true;
    }
    if (hit.id === s.first?.id) {
      p.report("info", `${s.name}: pick a different second solid.`);
      return true;
    }
    s.second = hit;
    p.report("info", `${s.name}: second solid selected (${hit.id}). Press Enter to execute.`);
    return true;
  }
  function pickGroup(hits: EditHit[], _mode: M2PickMode) {
    const s = d;
    if (!s) return false;
    if (s.busy || !live(s)) return true;
    if(s.name==="BooleanUnion"&&hits.length>=3){
      s.many=true;s.first=s.second=undefined;
      p.report("info","BooleanUnion: confirm the whole selected set with Enter to review the native replacement.");
      return true;
    }
    if (hits.length === 1) return pick(hits[0]);
    if (s.step === "first" && hits.length === 2 && hits.every(h => h.kind === "body" && h.owns()) && hits[0].id !== hits[1].id) {
      s.first = hits[0];
      s.second = hits[1];
      s.step = "second";
      p.report("info", `${s.name}: 2 solids selected. Press Enter to execute.`);
      return true;
    }
    p.report("info", `${s.name}: pick each solid in order.`);
    return true;
  }
  async function finish() {
    const s = d;
    if (!s) return false;
    if (s.busy) return true;
    if (!live(s)) {
      cancel(false);
      p.report("error", `${s.name}: selection expired.`);
      return true;
    }
    if(s.name==="BooleanUnion"&&(s.many||p.selected().length>=3)){
      // The viewport has now published the entire, current mixed/polymorphic
      // selection. Never silently reduce it to the remembered binary pair.
      cancel(false);
      if(!p.stageSelectedUnion?.(s.allow))p.report("error","BooleanUnion: select 3–16 editable loose solids before the native preview.");
      return true;
    }
    if (s.step === "first") {
      if (!s.first) {
        say(s);
        return true;
      }
      s.step = "second";
      say(s);
      return true;
    }
    if (!s.first || !s.second || s.first.id === s.second.id) {
      say(s);
      return true;
    }
    await commit(s);
    return true;
  }
  return {
    start(name, raw, _units, _chart, allow = () => true) {
      if (!isOrderedBooleanNameV2(name)) return false;
      if (raw.trim()) {
        p.report("info", `${name}: run without arguments and select two exact solids.`);
        return true;
      }
      const lease = p.current();
      if (!lease || !allow() || p.session()) {
        p.report("info", `${name}: select solids in a writable exact document first.`);
        return true;
      }
      const selected = p.selected();
      const pre: EditHit[] = [];
      for (const h of selected) if (h.kind === "body" && !pre.some(x => x.id === h.id)) pre.push(h);
      if (selected.length === 2 && pre.length === 2) {
        d = {name, lease, allow, step: "second", first: pre[0], second: pre[1], busy: false};
        void commit(d);
        return true;
      }
      if (selected.length === 1 && pre.length === 1) {
        d = {name, lease, allow, step: "second", first: pre[0], busy: false};
        say(d);
        return true;
      }
      d = {name, lease, allow, step: "first", busy: false};
      say(d);
      return true;
    },
    pick, pickGroup, finish, text: () => false, cancel, active: () => !!d,
  };
}
