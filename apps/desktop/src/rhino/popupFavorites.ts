import { useSyncExternalStore } from "react";
import { findCommandSpec } from "./commands";

export const MAX_POPUP_FAVORITES = 6;
const key = "tomo3d.popupFavorites.v1";
const empty: readonly string[] = Object.freeze([]);
const listeners = new Set<() => void>();

// Only command identities, never executable history text or user aliases.
export function canFavoriteCommand(name: string): boolean {
  return typeof name === "string" && /^[A-Za-z0-9_]{1,80}$/.test(name) &&
    !/^(Enter|Delete|Purge|New|Undo|Redo|Open|Save|SaveAs|Exit|Quit)$/i.test(name) &&
    findCommandSpec(name)?.name === name;
}

export function favoriteNames(value: unknown): readonly string[] {
  if (!Array.isArray(value)) return empty;
  const names = new Set<string>();
  for (const name of value) {
    if (canFavoriteCommand(name)) names.add(name);
    if (names.size === MAX_POPUP_FAVORITES) break;
  }
  return names.size ? Object.freeze([...names]) : empty;
}

function read(): readonly string[] {
  try {
    const raw = localStorage.getItem(key);
    return raw && raw.length <= 4096 ? favoriteNames(JSON.parse(raw)) : empty;
  } catch { return empty; }
}

let current: readonly string[] | undefined;
export const popupFavorites = () => current ??= read();

function update(next: readonly string[]) {
  const previous = current;
  if (previous && previous.length === next.length && next.every((name, i) => previous[i] === name)) return;
  current = next;
  listeners.forEach(notify => notify());
}

export function setPopupFavorites(names: readonly string[]): boolean {
  const next = favoriteNames(names);
  let persisted = true;
  try { localStorage.setItem(key, JSON.stringify(next)); }
  catch { persisted = false; }
  update(next);
  return persisted;
}

function subscribe(notify: () => void) {
  listeners.add(notify);
  return () => { listeners.delete(notify); };
}

export function usePopupFavorites() {
  return useSyncExternalStore(subscribe, popupFavorites, () => empty);
}
