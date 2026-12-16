/** Stop only the decorative sky's clock during a DOM-only drag. Resuming
 * continues from the paused phase instead of jumping by the drag duration. */
export function createMarqueeSkyClock() {
  let pausedAt: number | undefined;
  let pausedMs = 0;
  return (now: number, paused: boolean) => {
    if (paused) pausedAt ??= now;
    else if (pausedAt !== undefined) {
      pausedMs += now - pausedAt;
      pausedAt = undefined;
    }
    return (pausedAt ?? now) - pausedMs;
  };
}
