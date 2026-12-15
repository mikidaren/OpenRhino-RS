export interface PlanRequestGate {
  begin(ownsRequest?: () => boolean): number;
  invalidate(): void;
  isCurrent(id: number): boolean;
}

/**
 * Monotonic gate for async plan generation. `begin()` starts a new
 * current request; `invalidate()` abandons any in-flight request so
 * its late result can be discarded via `isCurrent(id)`.
 */
export function createPlanRequestGate(): PlanRequestGate {
  let current = 0;
  let owner: (() => boolean) | undefined;
  return {
    begin(ownsRequest?: () => boolean): number {
      current += 1;
      owner = ownsRequest;
      return current;
    },
    invalidate(): void {
      current += 1;
      owner = undefined;
    },
    isCurrent(id: number): boolean {
      return id > 0 && id === current && owner?.() !== false;
    },
  };
}
