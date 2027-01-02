import {associateDataPanelGraph} from "./dataPanelReport";
import {associateMassPropertiesGraph} from "./massPropertiesReport";
import {associatePhysicsReportGraph} from "./physicsSolveReports";
import type { BlueprintGraph, EvaluationResult } from "../../types/blueprint";

export type BlueprintEvaluationOutput=Readonly<{node:string;port:string}>;
export interface EvaluationBackend {
  evaluate(graph: BlueprintGraph,output?:BlueprintEvaluationOutput): Promise<EvaluationResult>;
  dispose(): void;
  resetPreview?(): void;
}

export type BuildOutcome =
  | { state: "ready"; result: EvaluationResult }
  | { state: "failed"; error: unknown }
  | { state: "superseded" };

interface Job {
  graph: BlueprintGraph;
  done: Promise<BuildOutcome>;
  finish(outcome: BuildOutcome): void;
  sample: boolean;
}

// Canvas edits use structural sharing. Position is the only node field
// we can ignore (even a label can change a preview mesh's name).
export function sameEvaluationInputs(a: BlueprintGraph, b: BlueprintGraph): boolean {
  return a === b || (
    a.wires === b.wires && a.version === b.version &&
    a.name === b.name && a.description === b.description &&
    a.nodes.length === b.nodes.length && a.nodes.every((node, i) => {
      const other = b.nodes[i];
      return node === other || (
        node.id === other.id && node.kind === other.kind &&
        node.params === other.params && node.label === other.label &&
        node.preview === other.preview
      );
    })
  );
}

/**
 * One runtime per workbench. Edits invalidate publication synchronously,
 * before the debounce window. Only the newest waiting graph is retained.
 * The backend receives immutable graph snapshots, never live UI state.
 */
export class EvaluationRuntime {
  private revision = 0;
  private published?: import("./bakeOwnership").CurrentEvaluation & {graph:BlueprintGraph};
  get currentEvaluation() { return this.published ?? null; }

  private active?: Job;
  private latest?: Job;
  private timer?: ReturnType<typeof setTimeout>;
  private automatic = true;
  private scrubAt?: number;
  private lastSample = -Infinity;

  constructor(
    private graph: BlueprintGraph,
    private readonly backend: EvaluationBackend,
    private readonly publish: (outcome: BuildOutcome, graph: BlueprintGraph) => void,
    private readonly busy: (value: boolean) => void,
  ) {}

  get current(): BlueprintGraph { return this.graph; }

  private clearTimer() {
    if (this.timer !== undefined) clearTimeout(this.timer);
    this.timer = undefined;
  }

  private schedule() {
    this.clearTimer();
    if (this.automatic) this.timer = setTimeout(() => void this.build(), 220);
  }

  setAutomatic(enabled: boolean) {
    this.scrubAt = undefined;
    this.automatic = enabled;
    this.schedule();
  }

  change(next: BlueprintGraph, kinetic: boolean | "scrub" = false) {
    const previous = this.graph;
    this.graph = next;
    if (sameEvaluationInputs(previous, next)) return;
    this.published = undefined;
    // Continuous motion would starve if every animation tick invalidated
    // the in-flight sample. A regular edit always supersedes that sample.
    if (!kinetic || (this.latest && !this.latest.sample)) this.invalidate();
    if (kinetic === "scrub" && this.automatic) {
      // Retain the newest snapshot without starving the first preview. Never
      // enqueue a stale intermediate frame behind a busy worker.
      this.clearTimer();
      this.sampleScrub();
      return;
    }
    this.scrubAt = undefined;
    this.schedule();
    if (kinetic && this.automatic && !this.active && performance.now() - this.lastSample >= 300) {
      this.lastSample = performance.now();
      void this.request(true);
    }
  }

  private sampleScrub() {
    const now = performance.now();
    const remaining = (this.scrubAt ?? -Infinity) + 150 - now;
    if (remaining > 0 || this.active) {
      this.scrubAt ??= -Infinity;
      this.timer = setTimeout(() => this.sampleScrub(), remaining > 0 ? remaining : 150);
      return;
    }
    this.scrubAt = now;
    void this.request(true);
  }

  endScrub() {
    if (this.scrubAt === undefined) return;
    this.scrubAt = undefined;
    this.clearTimer();
    if (this.automatic && !this.published) void this.build();
  }

  invalidate() {
    this.scrubAt = undefined;
    this.published = undefined;
    this.clearTimer();
    if (this.latest) {
      this.latest.finish({ state: "superseded" });
      this.latest = undefined;
      this.busy(false);
    }
  }

  resetProject() {
    // A pending read belongs to the previous project. Keep an idle worker warm.
    if (this.active) this.dispose();
    else {this.invalidate();this.backend.resetPreview?.();}
  }

  /** Manual preview mode does not make opening a standalone graph wait for a solve. */
  buildAfterOpen(standaloneBlueprint = false): Promise<BuildOutcome | {state:"deferred"}> {
    return standaloneBlueprint && !this.automatic ? Promise.resolve({state:"deferred"}) : this.build();
  }

  build(): Promise<BuildOutcome> {
    this.clearTimer();
    return this.request(false);
  }

  private request(sample: boolean): Promise<BuildOutcome> {
    this.published = undefined;
    if (this.latest && sameEvaluationInputs(this.latest.graph, this.graph)) {
      if (!sample) this.latest.sample = false;
      return this.latest.done;
    }
    this.latest?.finish({ state: "superseded" });
    let finish!: (outcome: BuildOutcome) => void;
    const done = new Promise<BuildOutcome>((resolve) => { finish = resolve; });
    this.latest = { graph: this.graph, done, finish, sample };
    this.busy(true);
    if (!this.active) void this.run(this.latest);
    return done;
  }

  private async run(job: Job) {
    this.active = job;
    let outcome: BuildOutcome;
    try {
      outcome = { state: "ready", result: await this.backend.evaluate(job.graph) };
    } catch (error) {
      outcome = { state: "failed", error };
    }
    if (this.active !== job) return;
    this.active = undefined;
    if (this.latest === job) {
      this.latest = undefined;
      this.busy(false);
      // A lagging kinetic sample can still be displayed, never baked.
      if (outcome.state === "ready" && sameEvaluationInputs(job.graph,this.graph)) {
        // A successful sample of the final inputs already satisfies the idle build.
        if (job.sample) this.clearTimer();
        this.published = {result:outcome.result,revision:++this.revision,graph:job.graph};
      }
      if(outcome.state==="ready"){associatePhysicsReportGraph(outcome.result,job.graph);associateMassPropertiesGraph(outcome.result,job.graph);associateDataPanelGraph(outcome.result,job.graph);}
      job.finish(outcome);
      this.publish(outcome, job.graph);
    } else if (this.latest) {
      void this.run(this.latest);
    }
  }

  dispose() {
    this.invalidate();
    this.active = undefined;
    this.backend.dispose();
  }
}
