export interface WorkflowR69History {
  historyEntries: string[];
  commandsExecuted: number;
  lastNonEnterRaw: string | null;
}

export function createWorkflowR69History(): WorkflowR69History {
  return { historyEntries: [], commandsExecuted: 0, lastNonEnterRaw: null };
}

export function recordWorkflowR69History(history: WorkflowR69History, cmd: string, rawArgs: string): void {
  const args = rawArgs?.trim();
  const entry = args ? `${cmd} ${args}` : cmd;
  history.commandsExecuted += 1;
  history.historyEntries.push(entry);
  if (history.historyEntries.length > 300) {
    history.historyEntries.splice(0, history.historyEntries.length - 300);
  }
  if (cmd !== "enter") history.lastNonEnterRaw = entry;
}

export function prependWorkflowR69History(active: WorkflowR69History, deferred: WorkflowR69History): void {
  if (deferred.commandsExecuted === 0) return;
  active.historyEntries = [...deferred.historyEntries, ...active.historyEntries].slice(-300);
  active.commandsExecuted += deferred.commandsExecuted;
  active.lastNonEnterRaw ??= deferred.lastNonEnterRaw;
}
