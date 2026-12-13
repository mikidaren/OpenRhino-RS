import type { KeyboardEvent } from "react";

// Keep native button activation, but don't also repeat the last modeling command.
export function stopViewportToolKeys(event: KeyboardEvent<HTMLElement>) {
  if (event.key === "Enter" || event.key === " ") event.stopPropagation();
}
