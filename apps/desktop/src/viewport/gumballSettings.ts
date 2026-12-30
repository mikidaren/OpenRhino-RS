import { useSyncExternalStore } from "react";

export type GumballSpace = "world" | "object" | "cplane";

export interface GumballSettings {
  space: GumballSpace;
  angleSnap: boolean;
  resetVersion: number;
}

export type GumballSettingsPatch = Partial<Pick<GumballSettings, "space" | "angleSnap">>;

let settings: GumballSettings = { space: "world", angleSnap: true, resetVersion: 0 };

const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of [...listeners]) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getGumballSettings(): GumballSettings {
  return settings;
}

export function setGumballSettings(patch: GumballSettingsPatch): void {
  const space = (patch.space === "world" || patch.space === "object" || patch.space === "cplane")
    ? patch.space
    : settings.space;
  const angleSnap = typeof patch.angleSnap === "boolean" ? patch.angleSnap : settings.angleSnap;
  if (space === settings.space && angleSnap === settings.angleSnap) return;
  settings = { ...settings, space, angleSnap };
  emit();
}

export function resetGumballPivot(): void {
  settings = { ...settings, resetVersion: settings.resetVersion + 1 };
  emit();
}

export function useGumballSettings(): GumballSettings {
  return useSyncExternalStore(subscribe, getGumballSettings, getGumballSettings);
}
