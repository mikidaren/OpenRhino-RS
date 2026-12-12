export interface PlanRequestGate {
  begin(): number;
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
  return {
    begin(): number {
      current += 1;
      return current;
    },
    invalidate(): void {
      current += 1;
    },
    isCurrent(id: number): boolean {
      return id > 0 && id === current;
    },
  };
}
