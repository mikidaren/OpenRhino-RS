import { citationDoi, type ExperimentResult, type ExportFormat, type PluginExporter, type PluginPanel } from "./contributions";
export type { ExperimentResult, ExportFormat, PanelProps, PluginExporter, PluginPanel } from "./contributions";
export { bibtex } from "./contributions";
import type { ExperimentInput, ExperimentManifest, SolverBackend } from "./experiment";
export type { ExperimentInput, ExperimentManifest, SolverBackend, SurfacePhysics, MaterialCalibration } from "./experiment";
export { surfacePhysics } from "./experiment";
import { connectCommandRegistry, commandKey, isBundledCommand, isPluginManager } from "./commandNames";
export type { PluginScene } from "./scene";
import type { PluginScene } from "./scene";
import type { PluginCommandContext } from "../app/commands/pluginCommands";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { ParameterSchema, ParameterValues } from "./parameters";
export type { ParameterSpec, ParameterSchema, ParameterValues } from "./parameters";
import { readBrandPreference } from "../core/brandStorage";
/* SPDX-License-Identifier: MIT — Public Plugin SDK interface layer remains MIT-licensed under the Open-Core Plugin SDK Exception; core platform is AGPL-3.0-only / Commercial Dual-Licensed (see LICENSE & LICENSE-COMMERCIAL.md). */
/*
 * TOMO3D Plugin SDK (Wave Q-24B).
 *
 * A tiny, dependency-free registry for Rhino 9-style plug-ins contributed
 * by the community or shipped as official packages. A plug-in is described
 * by a plain JSON {@link PluginManifest} plus optional lifecycle hooks
 * (`onEnable` / `onDisable`). Manifests can be registered programmatically
 * (official plug-ins such as MIT UNA and UCL Space Syntax) or imported at
 * runtime from a custom `.json` file through the Plug-in Manager.
 *
 * Enable/disable is HOT: toggling a plug-in takes effect immediately in
 * the running session (subscribers are notified) — no restart required.
 * The enabled set and any user-imported custom manifests are persisted to
 * `localStorage` so the manager remembers them between sessions.
 */

/** Storage abstraction so the registry can be tested without a DOM. */
export interface PluginStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/** An academic / project reference attached to a plug-in. */
export interface PluginCitation {
  doi?: string;
  label: string;
  url?: string;
}

/** Plain-JSON description of a plug-in. This is what `.json` imports provide. */
export interface PluginManifest {
  solverBackend?: SolverBackend;
  /** Stable machine id, e.g. `"mit-una"` or `"ucl-space-syntax"`. */
  id: string;
  /** Display name, e.g. `"MIT Urban Network Analysis"`. */
  name: string;
  /** Semantic-ish version string, e.g. `"1.0.0"`. */
  version: string;
  author?: string;
  description?: string;
  /** `"official"` for bundled TOMO3D packages, `"custom"` for imports. */
  kind?: "official" | "custom";
  /** Rhino command names this plug-in contributes, e.g. `["CommercialCluster"]`. */
  commands?: string[];
  /** Blueprint node kinds this plug-in contributes, e.g. `["math.una_reach_gravity"]`. */
  nodes?: string[];
  /** Academic citations shown in the plug-in manager. */
  citations?: PluginCitation[];
  /** Project homepage. */
  homepage?: string;
}

/** Scene reads return detached snapshots. No document refs or arbitrary commit access. */
export interface PluginHostApi extends Pick<PluginCommandContext,
  "allMeshesNow" | "finishCreatedMesh" | "finishCreatedCurve" | "log"> {
  readScene(): PluginScene;
  solveScene: import("./science").SceneSolver;
  /** Publish all result geometry in a single document transaction. */
  publish(meshes: TriMeshData[], curves: CurveData[], label: string, resultLayer?: string): boolean;
}

export interface PluginInvocation {
  name: string;
  host: PluginHostApi;
  report?: (data: Omit<ExperimentResult, "manifest">, calibration?: ExperimentInput["calibration"]) => void;
  experiment(input: ExperimentInput): ExperimentManifest;
  parameters: ParameterValues;
  options: Readonly<Record<string, string>>;
  optNum(aliases: string[], fallback: number): number;
  optBool(aliases: string[], fallback: boolean): boolean;
}

export type PluginCommandHandler = (input: PluginInvocation) => boolean | Promise<boolean>;

export interface PluginCommand {
  fields?: ParameterSchema;
  schema: ParameterSchema;
  handler: PluginCommandHandler;
}

interface CommandRoute extends PluginCommand {
  manifest: PluginManifest;
  name: string;
}

/** A registered plug-in: a manifest plus optional lifecycle hooks. */
export interface Tomo3DPlugin {
  selfCheck?: () => Promise<string> | string;
  panels?: Readonly<Record<string, PluginPanel>>;
  exporters?: Readonly<Partial<Record<ExportFormat, PluginExporter>>>;
  /** Executable contributions are programmatic only. JSON commands remain metadata. */
  commands?: Readonly<Record<string, PluginCommandHandler | PluginCommand>>;
  manifest: PluginManifest;
  /** Called when the plug-in becomes enabled (hot, in-session). */
  onEnable?: () => void;
  /** Called when the plug-in becomes disabled (hot, in-session). */
  onDisable?: () => void;
}

/** Snapshot handed to registry subscribers after every change. */
export interface PluginRegistrySnapshot {
  plugins: Tomo3DPlugin[];
  enabledIds: string[];
}

export type PluginRegistryListener = (snapshot: PluginRegistrySnapshot) => void;

export const PLUGIN_ENABLED_STORAGE_KEY = "tomo3d.plugins.enabled.v1";
export const PLUGIN_DISABLED_STORAGE_KEY = "tomo3d.plugins.disabled.v1";
export const PLUGIN_CUSTOM_STORAGE_KEY = "tomo3d.plugins.custom.v1";

function defaultStorage(): PluginStorage | null {
  try {
    const ls = (globalThis as { localStorage?: PluginStorage }).localStorage;
    if (!ls) return null;
    // Probe: some environments expose localStorage but throw on access.
    const probe = "__tomo3d_plugins_probe__";
    ls.setItem(probe, "1");
    ls.removeItem(probe);
    return ls;
  } catch {
    return null;
  }
}

/** Validate + normalise an unknown value into a {@link PluginManifest}. */
export function normalizePluginManifest(raw: unknown): PluginManifest {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    throw new Error("Plugin manifest must be a JSON object.");
  }
  const m = raw as Record<string, unknown>;
  const id = typeof m.id === "string" ? m.id.trim() : "";
  const name = typeof m.name === "string" ? m.name.trim() : "";
  if (!id) throw new Error('Plugin manifest is missing a non-empty "id".');
  if (!name) throw new Error('Plugin manifest is missing a non-empty "name".');
  const stringList = (value: unknown): string[] =>
    Array.isArray(value)
      ? value.filter((v): v is string => typeof v === "string" && v.trim().length > 0).map((v) => v.trim())
      : [];
  const citations: PluginCitation[] = [];
  if (Array.isArray(m.citations)) {
    for (const c of m.citations) {
      if (typeof c === "string" && c.trim()) citations.push({ label: c.trim() });
      else if (c && typeof c === "object") {
        const o = c as Record<string, unknown>;
        const label = typeof o.label === "string" ? o.label.trim() : "";
        const url = typeof o.url === "string" && o.url.trim() ? o.url.trim() : undefined;
        const doi = citationDoi(typeof o.doi === "string" ? o.doi : undefined) ?? citationDoi(url);
        if (label) citations.push({ label, ...(url ? { url } : {}), ...(doi ? { doi } : {}) });
      }
    }
  }
  const kindRaw = typeof m.kind === "string" ? m.kind.toLowerCase() : "";
  return {
    id,
    name,
    version: typeof m.version === "string" && m.version.trim() ? m.version.trim() : "1.0.0",
    author: typeof m.author === "string" && m.author.trim() ? m.author.trim() : undefined,
    description: typeof m.description === "string" ? m.description : undefined,
    kind: kindRaw === "official" ? "official" : "custom",
    solverBackend: m.solverBackend === "rust-bvh" || m.solverBackend === "analytic" || m.solverBackend === "hybrid"
      ? m.solverBackend : undefined,
    commands: stringList(m.commands),
    nodes: stringList(m.nodes),
    citations,
    homepage: typeof m.homepage === "string" && m.homepage.trim() ? m.homepage.trim() : undefined,
  };
}

/** Parse a `.json` plug-in file's text into a validated manifest. */
export function parsePluginManifestJson(text: string): PluginManifest {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch (err) {
    throw new Error(`Invalid plug-in JSON: ${err instanceof Error ? err.message : String(err)}`);
  }
  return normalizePluginManifest(parsed);
}

/**
 * In-session plug-in registry with hot enable/disable and `localStorage`
 * persistence of the enabled set plus user-imported custom manifests.
 */
export class PluginRegistry {
  private readonly routes = new Map<string, CommandRoute>();

  resolveCommand(name: string): CommandRoute | undefined {
    return this.routes.get(commandKey(name));
  }

  panels(id: string): Readonly<Record<string, PluginPanel>> {
    return this.isEnabled(id) ? this.plugins.get(id)?.panels ?? {} : {};
  }

  exporter(id: string, format: ExportFormat): PluginExporter | undefined {
    return this.isEnabled(id) ? this.plugins.get(id)?.exporters?.[format] : undefined;
  }

  private removeRoutes(id: string): void {
    for (const [key, route] of this.routes) {
      if (route.manifest.id === id) this.routes.delete(key);
    }
  }

  private readonly plugins = new Map<string, Tomo3DPlugin>();
  private enabled = new Set<string>();
  private disabled = new Set<string>();
  private readonly listeners = new Set<PluginRegistryListener>();
  private readonly storage: PluginStorage | null;

  constructor(storage?: PluginStorage | null) {
    this.storage = storage === undefined ? defaultStorage() : storage;
    this.restore();
  }

  /** Register (or replace) a plug-in. New plug-ins start enabled unless persisted state says otherwise. */
  register(plugin: Tomo3DPlugin): Tomo3DPlugin {
    return this.registerInternal(plugin, true);
  }

  private registerInternal(plugin: Tomo3DPlugin, notifyAfter: boolean): Tomo3DPlugin {
    const manifest = normalizePluginManifest(plugin.manifest);
    const existing = this.plugins.get(manifest.id);
    if (existing?.manifest.kind === "official" && manifest.kind === "custom") {
      // A user-imported custom manifest must never replace a registered official plug-in.
      return existing;
    }
    // Validate the complete replacement before removing live handlers.
    const incoming = new Map<string, CommandRoute>();
    const names = new Map(manifest.commands?.map(name => [commandKey(name), name]));
    for (const [raw, contribution] of Object.entries(plugin.commands ?? {})) {
      const { handler, schema } = typeof contribution === "function"
        ? { handler: contribution, schema: {} } : contribution;
      const key = commandKey(raw);
      const owner = this.routes.get(key)?.manifest.id;
      if (!key || typeof handler !== "function" || incoming.has(key) || isPluginManager(key)
        || (isBundledCommand(key) && manifest.kind !== "official") || (owner && owner !== manifest.id)) {
        throw new Error(`Invalid or conflicting plug-in command "${raw}".`);
      }
      const name = names.get(key) ?? raw.trim();
      names.set(key, name);
      incoming.set(key, { name, handler, manifest, schema, fields: typeof contribution === "function" ? undefined : contribution.fields });
    }
    if (incoming.size) manifest.commands = [...names.values()];
    // Dispose the previous instance before replacing it so lifecycle hooks stay balanced.
    if (existing && this.enabled.has(manifest.id)) {
      this.invokeHook(existing.onDisable);
    }
    this.removeRoutes(manifest.id);
    for (const [key, route] of incoming) this.routes.set(key, route);
    const isNew = !existing;
    this.plugins.set(manifest.id, {
      manifest, commands: plugin.commands, selfCheck: plugin.selfCheck, panels: plugin.panels, exporters: plugin.exporters,
      onEnable: plugin.onEnable, onDisable: plugin.onDisable,
    });
    if (isNew) {
      if (this.disabled.has(manifest.id)) {
        // The user explicitly disabled this plug-in: never auto-enable it.
      } else if (manifest.kind === "official") {
        // Newly shipped official plug-ins start enabled for returning users.
        this.enabled.add(manifest.id);
      } else if (!this.restoredEnabledIds || this.restoredEnabledIds.has(manifest.id)) {
        // No persisted state yet, or it was enabled before: custom defaults to enabled.
        this.enabled.add(manifest.id);
      }
    } else if (existing && existing.manifest.kind === "custom" && manifest.kind === "official" && !this.disabled.has(manifest.id)) {
      // An official package taking over a restored custom id starts enabled unless explicitly disabled.
      this.enabled.add(manifest.id);
    }
    this.persistEnabled();
    if (!isNew && existing && (existing.manifest.kind === "custom" || manifest.kind === "custom")) {
      // Keep persisted custom manifests in sync (e.g. drop a stale custom shadowed by an official id).
      this.persistCustom();
    }
    if (notifyAfter) this.notify();
    return this.plugins.get(manifest.id) as Tomo3DPlugin;
  }

  /** Convenience: register from a bare manifest object. */
  registerManifest(manifest: PluginManifest): Tomo3DPlugin {
    return this.register({ manifest });
  }

  /** Import + register a custom plug-in from JSON text (a `.json` file). Persisted across sessions. */
  importManifestJson(text: string): Tomo3DPlugin {
    return this.importCustomManifest(parsePluginManifestJson(text));
  }

  /** Import + register a custom plug-in from an already-parsed object. */
  importManifest(raw: unknown): Tomo3DPlugin {
    return this.importCustomManifest(normalizePluginManifest(raw));
  }

  private importCustomManifest(manifest: PluginManifest): Tomo3DPlugin {
    const existing = this.plugins.get(manifest.id);
    if (existing?.manifest.kind === "official") {
      // A custom import must never shadow a bundled official plug-in. Fail loudly instead of
      // silently returning the official one, which would make the UI report a false success.
      throw new Error(
        `Cannot import plug-in "${manifest.id}": the id is already used by the official plug-in "${existing.manifest.name}".`,
      );
    }
    manifest.kind = "custom";
    const plugin = this.registerInternal({ manifest }, false);
    this.enabled.add(manifest.id);
    this.disabled.delete(manifest.id);
    this.persistEnabled();
    this.persistDisabled();
    this.persistCustom();
    this.notify();
    return plugin;
  }

  /** Remove a plug-in. Only custom (user-imported) plug-ins can be removed. */
  unregister(id: string): boolean {
    const existing = this.plugins.get(id);
    if (!existing || existing.manifest.kind === "official") return false;
    if (this.enabled.has(id)) this.invokeHook(existing.onDisable);
    this.removeRoutes(id);
    this.plugins.delete(id);
    this.enabled.delete(id);
    this.disabled.delete(id);
    this.persistEnabled();
    this.persistDisabled();
    this.persistCustom();
    this.notify();
    return true;
  }

  get(id: string): Tomo3DPlugin | undefined {
    return this.plugins.get(id);
  }

  has(id: string): boolean {
    return this.plugins.has(id);
  }

  /** All registered plug-ins, in registration order. */
  list(): Tomo3DPlugin[] {
    return [...this.plugins.values()];
  }

  /** Ids of currently enabled plug-ins. */
  enabledIds(): string[] {
    return [...this.enabled].filter((id) => this.plugins.has(id));
  }

  enabledPlugins(): Tomo3DPlugin[] {
    return this.list().filter((p) => this.enabled.has(p.manifest.id));
  }

  isEnabled(id: string): boolean {
    return this.enabled.has(id);
  }

  /** Hot-enable a plug-in: takes effect immediately, hooks + subscribers fire. */
  enable(id: string): boolean {
    const plugin = this.plugins.get(id);
    if (!plugin) return false;
    this.disabled.delete(id);
    this.persistDisabled();
    if (!this.enabled.has(id)) {
      this.enabled.add(id);
      this.invokeHook(plugin.onEnable);
      this.persistEnabled();
      this.notify();
    }
    return true;
  }

  /** Hot-disable a plug-in: takes effect immediately, hooks + subscribers fire. */
  disable(id: string): boolean {
    const plugin = this.plugins.get(id);
    if (!plugin) return false;
    this.disabled.add(id);
    this.persistDisabled();
    if (this.enabled.has(id)) {
      this.enabled.delete(id);
      this.invokeHook(plugin.onDisable);
      this.persistEnabled();
      this.notify();
    }
    return true;
  }

  /** Hot-toggle a plug-in; returns the new enabled state (false for unknown ids). */
  toggle(id: string): boolean {
    if (!this.plugins.has(id)) return false;
    if (this.isEnabled(id)) {
      this.disable(id);
      return false;
    }
    this.enable(id);
    return true;
  }

  setEnabled(id: string, enabled: boolean): boolean {
    return enabled ? this.enable(id) : this.disable(id);
  }

  /** Subscribe to registry changes; returns an unsubscribe function. */
  subscribe(listener: PluginRegistryListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  snapshot(): PluginRegistrySnapshot {
    return { plugins: this.list(), enabledIds: this.enabledIds() };
  }

  private invokeHook(hook?: () => void): void {
    if (!hook) return;
    try {
      hook();
    } catch {
      // Lifecycle hooks must not corrupt registry state or persistence.
    }
  }

  private notify(): void {
    const snap = this.snapshot();
    for (const listener of [...this.listeners]) {
      try {
        listener(snap);
      } catch {
        // One misbehaving subscriber must not stop the others or break the toggle.
      }
    }
  }

  // -- persistence -------------------------------------------------------

  private restoredEnabledIds: Set<string> | null = null;

  private restore(): void {
    if (!this.storage) return;
    try {
      const enabledRaw = readBrandPreference(this.storage, PLUGIN_ENABLED_STORAGE_KEY);
      if (enabledRaw) {
        const parsed: unknown = JSON.parse(enabledRaw);
        if (Array.isArray(parsed)) {
          this.restoredEnabledIds = new Set(parsed.filter((v): v is string => typeof v === "string"));
        }
      }
    } catch {
      this.restoredEnabledIds = null;
    }
    try {
      const disabledRaw = readBrandPreference(this.storage, PLUGIN_DISABLED_STORAGE_KEY);
      if (disabledRaw) {
        const parsed: unknown = JSON.parse(disabledRaw);
        if (Array.isArray(parsed)) {
          this.disabled = new Set(parsed.filter((v): v is string => typeof v === "string"));
        }
      }
    } catch {
      // Corrupt disabled list: treat every plug-in as not explicitly disabled.
    }
    try {
      const customRaw = readBrandPreference(this.storage, PLUGIN_CUSTOM_STORAGE_KEY);
      if (customRaw) {
        const parsed: unknown = JSON.parse(customRaw);
        if (Array.isArray(parsed)) {
          for (const item of parsed) {
            try {
              const manifest = normalizePluginManifest(item);
              manifest.kind = "custom";
              this.plugins.set(manifest.id, { manifest });
              if (
                !this.disabled.has(manifest.id) &&
                (!this.restoredEnabledIds || this.restoredEnabledIds.has(manifest.id))
              ) {
                // An explicit disable always wins over a stale enabled entry.
                this.enabled.add(manifest.id);
              }
            } catch {
              // Skip malformed persisted entries rather than failing startup.
            }
          }
        }
      }
    } catch {
      // Corrupt storage must never break the app; fall back to defaults.
    }
  }

  private persistEnabled(): void {
    if (!this.storage) return;
    try {
      this.storage.setItem(PLUGIN_ENABLED_STORAGE_KEY, JSON.stringify(this.enabledIds()));
    } catch {
      // Storage full/blocked: hot toggling still works in-session.
    }
  }

  private persistDisabled(): void {
    if (!this.storage) return;
    try {
      this.storage.setItem(PLUGIN_DISABLED_STORAGE_KEY, JSON.stringify([...this.disabled]));
    } catch {
      // See persistEnabled.
    }
  }

  private persistCustom(): void {
    if (!this.storage) return;
    try {
      const customs = this.list()
        .filter((p) => p.manifest.kind === "custom")
        .map((p) => p.manifest);
      this.storage.setItem(PLUGIN_CUSTOM_STORAGE_KEY, JSON.stringify(customs));
    } catch {
      // See persistEnabled.
    }
  }
}

export function createPluginRegistry(storage?: PluginStorage | null): PluginRegistry {
  return new PluginRegistry(storage);
}

/** Shared default registry used by the App and the Plug-in Manager modal. */
export const pluginRegistry: PluginRegistry = new PluginRegistry();
connectCommandRegistry(pluginRegistry);

export function getDefaultPluginRegistry(): PluginRegistry {
  return pluginRegistry;
}
