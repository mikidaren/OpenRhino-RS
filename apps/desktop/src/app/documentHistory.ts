const LIMIT = 40;

function append<T>(stack: T[], snapshot: T) {
  if (stack.length === LIMIT) stack.shift();
  stack.push(snapshot);
}

/**
 * Synchronous owner of a document's generation and both history stacks.
 * Capture supplies a detached snapshot. The host validates before writing,
 * and publishes synchronously (no nested edits); never advance the timeline
 * on a thrown capture/restore. UI renders are not transaction boundaries.
 */
export class DocumentHistory<T> {
  private readonly past: T[] = [];
  private readonly future: T[] = [];
  private generation = {};
  private version = 0;
  private stackVersion = 0;

  get session() { return this.generation; }
  get revision() { return this.version; }
  get marker() { return this.stackVersion; }
  get hasHistory() { return !!(this.past.length || this.future.length); }
  some(predicate: (frame: Readonly<T>) => boolean) { return this.past.some(predicate) || this.future.some(predicate); }
  peek(direction: "undo" | "redo"): Readonly<T> | undefined {
    const stack = direction === "undo" ? this.past : this.future;
    return stack[stack.length - 1];
  }

  clear() {
    this.past.length = this.future.length = 0;
    this.stackVersion++;
  }

  /** A compound gesture may checkpoint once before several live updates. */
  checkpoint(snapshot: T) {
    append(this.past, snapshot);
    this.future.length = 0;
    this.stackVersion++;
  }

  commit(capture: () => T, publish: () => void, mode: "record" | "update" | "replace" = "record") {
    if (mode === "record") {
      const before = capture();
      publish();
      this.checkpoint(before);
    } else {
      publish();
      if (mode === "replace") {
        this.generation = {};
        this.clear();
      }
    }
    this.version++;
  }

  undo(capture: (target: Readonly<T>) => T, restore: (snapshot: T) => void) {
    return this.transfer(this.past, this.future, capture, restore);
  }

  redo(capture: (target: Readonly<T>) => T, restore: (snapshot: T) => void) {
    return this.transfer(this.future, this.past, capture, restore);
  }

  private transfer(from: T[], to: T[], capture: (target: Readonly<T>) => T, restore: (snapshot: T) => void) {
    if (!from.length) return false;
    const target = from[from.length - 1]!;
    const current = capture(target);
    restore(target);
    from.pop();
    append(to, current);
    this.stackVersion++;
    this.version++;
    return true;
  }
}
