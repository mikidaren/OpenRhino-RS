import { describe, expect, it } from 'vitest';
import { createPlanRequestGate } from '../ai/planRequest';

type Gate = ReturnType<typeof createPlanRequestGate>;

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

/** Simulates awaiting a plan and applying it only if it is still current. */
async function settle(
  gate: Gate,
  id: number,
  request: { promise: Promise<string> },
  applied: string[],
): Promise<void> {
  const value = await request.promise;
  if (gate.isCurrent(id)) {
    applied.push(value);
  }
}

describe('createPlanRequestGate', () => {
  it('makes only the newest request current', () => {
    const gate = createPlanRequestGate();

    const first = gate.begin();
    const second = gate.begin();

    expect(second).toBeGreaterThan(first);
    expect(gate.isCurrent(first)).toBe(false);
    expect(gate.isCurrent(second)).toBe(true);
  });

  it('ignores an older deferred response that resolves after a newer one', async () => {
    const gate = createPlanRequestGate();
    const applied: string[] = [];

    const firstRequest = deferred<string>();
    const first = gate.begin();
    const firstSettled = settle(gate, first, firstRequest, applied);

    const secondRequest = deferred<string>();
    const second = gate.begin();
    const secondSettled = settle(gate, second, secondRequest, applied);

    secondRequest.resolve('newer');
    await secondSettled;
    firstRequest.resolve('older');
    await firstSettled;

    expect(applied).toEqual(['newer']);
    expect(gate.isCurrent(first)).toBe(false);
    expect(gate.isCurrent(second)).toBe(true);
  });

  it('does not resurrect a cleared request after a later request begins', async () => {
    const gate = createPlanRequestGate();
    const applied: string[] = [];

    const clearedRequest = deferred<string>();
    const cleared = gate.begin();
    const clearedSettled = settle(gate, cleared, clearedRequest, applied);

    gate.invalidate(); // e.g. the plan was cleared while the request was in flight
    expect(gate.isCurrent(cleared)).toBe(false);

    const laterRequest = deferred<string>();
    const later = gate.begin();
    const laterSettled = settle(gate, later, laterRequest, applied);

    clearedRequest.resolve('cleared');
    await clearedSettled;
    expect(applied).toEqual([]);
    expect(gate.isCurrent(cleared)).toBe(false);

    laterRequest.resolve('later');
    await laterSettled;

    expect(applied).toEqual(['later']);
    expect(gate.isCurrent(cleared)).toBe(false);
    expect(gate.isCurrent(later)).toBe(true);
  });

  it('keeps two panels isolated from each other', async () => {
    const left = createPlanRequestGate();
    const right = createPlanRequestGate();
    const appliedLeft: string[] = [];
    const appliedRight: string[] = [];

    const leftRequest = deferred<string>();
    const leftFirst = left.begin();
    const leftSettled = settle(left, leftFirst, leftRequest, appliedLeft);

    const rightRequest = deferred<string>();
    const rightId = right.begin();
    const rightSettled = settle(right, rightId, rightRequest, appliedRight);

    // Re-requesting/invalidating the left panel must not affect the right.
    left.invalidate();
    const leftSecond = left.begin();

    expect(left.isCurrent(leftFirst)).toBe(false);
    expect(left.isCurrent(leftSecond)).toBe(true);
    expect(right.isCurrent(rightId)).toBe(true);

    leftRequest.resolve('stale left');
    rightRequest.resolve('right');
    await leftSettled;
    await rightSettled;

    expect(appliedLeft).toEqual([]);
    expect(appliedRight).toEqual(['right']);
  });
});

it('drops a deferred result when its originating project is replaced, even before panel cleanup', async () => {
  const gate = createPlanRequestGate();
  let currentSession = 4;
  const originatingSession = currentSession;
  const stale = deferred<string>();
  const id = gate.begin(() => currentSession === originatingSession);
  const applied: string[] = [];
  const pending = settle(gate, id, stale, applied);
  expect(gate.isCurrent(id)).toBe(true);
  currentSession++;
  stale.resolve('old project Box');
  await pending;
  expect(applied).toEqual([]);
  expect(gate.isCurrent(id)).toBe(false);
});
