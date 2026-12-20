import type { ParsedCommand } from "../../../rhino/commands";
import { shouldCommitDefaultOnEmptyEnter } from "../../../rhino/interactive";
import type { InteractiveSessionState } from "../../../types/blueprint";
import type { CommandLog } from "./commandContracts";

export interface RepeatCommandPorts {
  finishFeature(): boolean;
  creasePending(): boolean;
  finishSubd(): boolean;
  pendingCommand(): ParsedCommand | null;
  interactive(): InteractiveSessionState | null;
  finishInteractive(): void;
  promptOpen(): boolean;
  last(): ParsedCommand | null;
  markRepeating(value: boolean): void;
  issue(parsed: ParsedCommand): Promise<void>;
  log: CommandLog;
}

/** Enter first belongs to the active picker or prompt. Only a free command bar repeats history. */
export function repeatCommand(ports: RepeatCommandPorts): void {
  if (ports.finishFeature() || ports.creasePending() || ports.finishSubd()) return;
  const pending = ports.pendingCommand();
  if (pending) { void ports.issue(pending); return; }
  const session = ports.interactive();
  if (session) {
    if (session.canFinishWithEnter || shouldCommitDefaultOnEmptyEnter(session)) ports.finishInteractive();
    return;
  }
  if (ports.promptOpen()) return;
  const last = ports.last();
  if (!last) { ports.log("info", "Nothing to repeat yet — run a command first."); return; }
  ports.log("command", last.spec.name);
  ports.markRepeating(true);
  void ports.issue({ ...last, options: { ...last.options } }).finally(() => ports.markRepeating(false));
}
