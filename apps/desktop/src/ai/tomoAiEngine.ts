import { localUsage, providerUsage, type TomoTokenUsage } from "./tomoTokenUsage";
import { readBrandPreference } from "../core/brandStorage";
import { simpleBoxDimensionHint, simpleBoxIntent } from "./simpleBoxIntent";
import { drawingInputNotice, drawingIntent } from "./drawingIntent";
import cadReconstructionMarkdown from "./skills/cad-plan-elevation-section/SKILL.md?raw";
import { asksToMove, moveHelpFor } from "./selectedMove";
/**
 * TOMO AI Engine (Wave P-4B) — pure TypeScript, no React, no network at import time.
 *
 * Deep `MikiRhino` adaptation for TOMO3D:
 *  - BYOK multi-provider config (local / DeepSeek / OpenAI / Gemini / Anthropic / Magpie)
 *  - `MikiRhino`-compatible `SKILL.md` parser + custom skill storage
 *  - 8 built-in TOMO / Miki architectural & research skills
 *  - deterministic local planner (ZH/EN) with zero `Math.random()`
 *  - live provider execution via `fetch`, gracefully falling back to the local planner
 */

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export type TomoAiProviderId = "local" | "deepseek" | "openai" | "gemini" | "anthropic" | "magpie";

export interface TomoAiProviderConfig {
  provider: TomoAiProviderId;
  baseUrl: string;
  model: string;
  apiKey: string;
  accountId?: string;
}

export interface TomoSkill {
  id: string;
  name: string;
  titleEn: string;
  titleZh: string;
  category: "architecture" | "urban" | "parametric" | "analysis" | "drafting" | "render" | "custom";
  descriptionEn: string;
  descriptionZh: string;
  triggers: string[];
  /** Executable CAD/Blueprint command script lines (for instant 1-click preview/run or LLM guidance). */
  commands: string[];
  /** Optional natural-language system instructions parsed from Markdown body (MikiRhino SKILL.md compatible). */
  instructions: string;
  source: "builtin" | "imported";
}

export interface TomoAiPlan {
  tokenUsage?: TomoTokenUsage;
  summary: string;
  providerUsed: TomoAiProviderId;
  skillId?: string;
  commands: string[];
  notes: string[];
  usedFallback?: boolean;
  needsDrawingInput?: boolean;
  needsBoxDimensions?: true;
}

export type TomoAiProviderMeta = {
  labelEn: string;
  labelZh: string;
  defaultBaseUrl: string;
  defaultModel: string;
  requiresKey: boolean;
};

// ---------------------------------------------------------------------------
// Provider defaults & safe storage
// ---------------------------------------------------------------------------

export const TOMO_AI_PROVIDERS: Record<TomoAiProviderId, TomoAiProviderMeta> = {
  local: {
    labelEn: "Local Offline Engine",
    labelZh: "本地零密钥引擎",
    defaultBaseUrl: "",
    defaultModel: "tomo-local",
    requiresKey: false,
  },
  deepseek: {
    labelEn: "DeepSeek",
    labelZh: "深度求索",
    defaultBaseUrl: "https://api.deepseek.com/v1",
    defaultModel: "deepseek-chat",
    requiresKey: true,
  },
  openai: {
    labelEn: "OpenAI",
    labelZh: "OpenAI",
    defaultBaseUrl: "https://api.openai.com/v1",
    defaultModel: "gpt-4o-mini",
    requiresKey: true,
  },
  gemini: {
    labelEn: "Google Gemini",
    labelZh: "谷歌 Gemini",
    defaultBaseUrl: "https://generativelanguage.googleapis.com/v1beta",
    defaultModel: "gemini-2.5-flash",
    requiresKey: true,
  },
  anthropic: {
    labelEn: "Anthropic Claude",
    labelZh: "Anthropic Claude",
    defaultBaseUrl: "https://api.anthropic.com",
    defaultModel: "claude-3-5-sonnet-latest",
    requiresKey: true,
  },
  magpie: {
    labelEn: "Magpie Gateway",
    labelZh: "Magpie 网关",
    defaultBaseUrl: "http://127.0.0.1:8787/v1",
    defaultModel: "magpie/group/miki",
    requiresKey: false,
  },
};

export const TOMO_AI_CONFIG_STORAGE_KEY = "tomo3d.tomoAi.providerConfig";
export const TOMO_AI_SKILLS_STORAGE_KEY = "tomo3d.tomoAi.customSkills";

function safeLocalStorage(): Storage | null {
  try {
    const ls = (globalThis as { localStorage?: Storage }).localStorage;
    return ls ?? null;
  } catch {
    return null;
  }
}

function isProviderId(value: unknown): value is TomoAiProviderId {
  return typeof value === "string" && Object.prototype.hasOwnProperty.call(TOMO_AI_PROVIDERS,value);
}

/** Default config for a provider (empty API key). */
export function defaultTomoAiConfig(provider: TomoAiProviderId = "local"): TomoAiProviderConfig {
  const meta = TOMO_AI_PROVIDERS[provider];
  return {
    provider,
    baseUrl: meta.defaultBaseUrl,
    model: meta.defaultModel,
    apiKey: "",
  };
}

/** Only persist non-secret preferences. Reject URL-embedded credentials,
 * query tokens and fragments, and permit HTTP only for loopback gateways. */
function destination(raw: string): string {
  try {
    const url = new URL(raw);
    if (url.username || url.password || url.search || url.hash) return "";
    const loopback = ["localhost","127.0.0.1","[::1]"].includes(url.hostname);
    if (url.protocol !== "https:" && !(url.protocol === "http:" && loopback)) return "";
    return url.origin + url.pathname.replace(/\/+$/, "");
  } catch { return ""; }
}

function preferences(cfg: TomoAiProviderConfig) {
  const meta = TOMO_AI_PROVIDERS[cfg.provider];
  return {
    provider: cfg.provider,
    baseUrl: destination(cfg.baseUrl) || meta.defaultBaseUrl,
    model: cfg.model.trim() || meta.defaultModel,
  };
}

export function loadTomoAiConfig(): TomoAiProviderConfig {
  const ls = safeLocalStorage();
  const fallback = defaultTomoAiConfig();
  if (!ls) return fallback;
  try {
    const current = ls.getItem(TOMO_AI_CONFIG_STORAGE_KEY);
    const raw = current ?? readBrandPreference(ls, TOMO_AI_CONFIG_STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<TomoAiProviderConfig> | null;
    if (!parsed || typeof parsed !== "object") return fallback;
    const cfg = defaultTomoAiConfig(isProviderId(parsed.provider) ? parsed.provider : "local");
    if (typeof parsed.baseUrl === "string") cfg.baseUrl = parsed.baseUrl;
    if (typeof parsed.model === "string") cfg.model = parsed.model;
    const safe = preferences(cfg);
    const clean = JSON.stringify(safe);
    if (current !== clean) {
      try { ls.setItem(TOMO_AI_CONFIG_STORAGE_KEY,clean); }
      catch { ls.removeItem(TOMO_AI_CONFIG_STORAGE_KEY); }
    }
    return {...safe,apiKey:""};
  } catch { return fallback; }
}

export function saveTomoAiConfig(cfg: TomoAiProviderConfig): void {
  try {
    safeLocalStorage()?.setItem(TOMO_AI_CONFIG_STORAGE_KEY,JSON.stringify(preferences(cfg)));
  } catch { /* Storage unavailable. Never fall back to serializing the session. */ }
}

// A spread, deserialized config or in-place retarget cannot convey authority.
// No provider account selector exists today: replacing a key changes account.
// Hosts with an account selector must send accountId changes through this gate.
const sessions = new WeakMap<TomoAiProviderConfig, TomoAiProviderConfig>();
function bound(cfg: TomoAiProviderConfig) {
  const saved = sessions.get(cfg);
  return !!saved && saved.provider === cfg.provider && saved.accountId === cfg.accountId &&
    saved.baseUrl === cfg.baseUrl && saved.apiKey === cfg.apiKey;
}

type Change = {provider:TomoAiProviderId} | {baseUrl:string} | {accountId:string} | {apiKey:string} | {model:string};
export function changeTomoAiConfig(prev:TomoAiProviderConfig, change:Change): TomoAiProviderConfig {
  const rejectOld = !bound(prev);
  sessions.delete(prev);
  if ("provider" in change) return defaultTomoAiConfig(change.provider);
  if ("baseUrl" in change) return {...prev,baseUrl:change.baseUrl,apiKey:""};
  if ("accountId" in change) return {...prev,accountId:change.accountId,apiKey:""};
  const next = "apiKey" in change ? {...prev,apiKey:change.apiKey}
    : {...prev,model:change.model,apiKey:rejectOld ? "" : prev.apiKey};
  if (next.apiKey) sessions.set(next,{...next});
  return next;
}

// ---------------------------------------------------------------------------
// SKILL.md parsing & custom skill storage
// ---------------------------------------------------------------------------

const COMMAND_FENCE_LANGS = new Set(["rhino", "tomo", "commands", "command", "text"]);

function slugify(value: string): string {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9\u4e00-\u9fff]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 64);
}

function splitList(value: string): string[] {
  const body = value.trim().replace(/^\[/, "").replace(/\]$/, "");
  if (!body) return [];
  return body
    .split(/[,，]/)
    .map((item) => item.trim().replace(/^["']|["']$/g, ""))
    .filter(Boolean);
}

function parseFrontmatter(frontmatter: string): Record<string, string> {
  const fields: Record<string, string> = {};
  for (const line of frontmatter.split(/\r?\n/)) {
    const match = /^([A-Za-z_][\w-]*)\s*:\s*(.*)$/.exec(line.trim());
    if (!match) continue;
    const key = match[1]!.toLowerCase();
    let value = match[2]!.trim();
    if ((value.startsWith('"') && value.endsWith('"')) || (value.startsWith("'") && value.endsWith("'"))) {
      value = value.slice(1, -1);
    }
    fields[key] = value;
  }
  return fields;
}

function coerceCategory(value: string | undefined): TomoSkill["category"] {
  const allowed: TomoSkill["category"][] = [
    "architecture",
    "urban",
    "parametric",
    "analysis",
    "drafting",
    "render",
    "custom",
  ];
  const normalized = (value ?? "").trim().toLowerCase();
  return (allowed as string[]).includes(normalized) ? (normalized as TomoSkill["category"]) : "custom";
}

/**
 * Parses a `MikiRhino`-compatible `SKILL.md`:
 *  - optional `--- ... ---` YAML-ish frontmatter (`name`, `title`, `title_zh`,
 *    `description`, `description_zh`, `category`, `triggers`)
 *  - fenced `rhino` / `tomo` / `commands` / `text` blocks become `commands`
 *  - the remaining prose becomes `instructions`
 *
 * Throws a descriptive `Error` only if the Markdown is completely empty.
 */
export function parseSkillMarkdown(rawMarkdown: string, fallbackId?: string): TomoSkill {
  if (!rawMarkdown || !rawMarkdown.trim()) {
    throw new Error("parseSkillMarkdown: SKILL.md content is empty — expected Markdown with an optional frontmatter block.");
  }

  let body = rawMarkdown.replace(/\r\n/g, "\n");
  let frontmatter: Record<string, string> = {};
  const fmMatch = /^---\n([\s\S]*?)\n---\n?/.exec(body);
  if (fmMatch) {
    frontmatter = parseFrontmatter(fmMatch[1] ?? "");
    body = body.slice(fmMatch[0].length);
  }

  const commands: string[] = [];
  const prose: string[] = [];
  const fence = /```([^\n`]*)\n([\s\S]*?)```/g;
  let cursor = 0;
  let match: RegExpExecArray | null;
  while ((match = fence.exec(body))) {
    prose.push(body.slice(cursor, match.index));
    cursor = fence.lastIndex;
    const lang = (match[1] ?? "").trim().split(/\s+/)[0]?.toLowerCase() ?? "";
    if (COMMAND_FENCE_LANGS.has(lang)) {
      for (const line of (match[2] ?? "").split("\n")) {
        const cmd = line.trim();
        if (cmd && !cmd.startsWith("#") && !cmd.startsWith("//")) commands.push(cmd);
      }
    } else {
      // Non-command blocks stay prose so their content survives as instructions.
      prose.push(match[0]);
    }
  }
  prose.push(body.slice(cursor));

  const instructions = prose
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();

  const name = (frontmatter.name ?? fallbackId ?? "custom-skill").trim();
  const titleEn = (frontmatter.title ?? name).trim();
  const titleZh = (frontmatter.title_zh ?? frontmatter.titlezh ?? titleEn).trim();
  const descriptionEn = (frontmatter.description ?? "").trim();
  const descriptionZh = (frontmatter.description_zh ?? frontmatter.descriptionzh ?? descriptionEn).trim();
  const triggers = splitList(frontmatter.triggers ?? "");
  const id = slugify(fallbackId ?? frontmatter.id ?? name) || `skill-${Date.now().toString(36)}`;

  return {
    id,
    name,
    titleEn,
    titleZh,
    category: coerceCategory(frontmatter.category),
    descriptionEn,
    descriptionZh,
    triggers,
    commands,
    instructions,
    source: "imported",
  };
}

function sanitizeSkill(value: unknown): TomoSkill | null {
  if (!value || typeof value !== "object") return null;
  const v = value as Record<string, unknown>;
  if (typeof v.id !== "string" || !v.id) return null;
  const strings = (input: unknown): string[] =>
    Array.isArray(input) ? input.filter((item): item is string => typeof item === "string") : [];
  const text = (input: unknown, fallback = ""): string => (typeof input === "string" ? input : fallback);
  return {
    id: v.id,
    name: text(v.name, v.id),
    titleEn: text(v.titleEn, text(v.name, v.id)),
    titleZh: text(v.titleZh, text(v.name, v.id)),
    category: coerceCategory(text(v.category)),
    descriptionEn: text(v.descriptionEn),
    descriptionZh: text(v.descriptionZh),
    triggers: strings(v.triggers),
    commands: strings(v.commands),
    instructions: text(v.instructions),
    source: v.source === "builtin" ? "builtin" : "imported",
  };
}

/** Loads imported custom skills from `localStorage` (empty in Node). */
export function loadCustomTomoSkills(): TomoSkill[] {
  const ls = safeLocalStorage();
  if (!ls) return [];
  try {
    const raw = readBrandPreference(ls, TOMO_AI_SKILLS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.map(sanitizeSkill).filter((skill): skill is TomoSkill => skill !== null);
  } catch {
    return [];
  }
}

/** Saves imported custom skills to `localStorage` (silently no-ops in Node). */
export function saveCustomTomoSkills(skills: TomoSkill[]): void {
  const ls = safeLocalStorage();
  if (!ls) return;
  try {
    ls.setItem(TOMO_AI_SKILLS_STORAGE_KEY, JSON.stringify(skills.map((skill) => ({ ...skill, source: "imported" as const }))));
  } catch {
    /* quota / privacy mode */
  }
}

// ---------------------------------------------------------------------------
// 8 built-in TOMO / Miki skills
// ---------------------------------------------------------------------------

const cadReconstructionSkill: TomoSkill = {
  ...parseSkillMarkdown(cadReconstructionMarkdown),
  source: "builtin",
};

export function planCadReconstructionWorkflow(prompt: string, zh = /[\u4e00-\u9fff]/.test(prompt)): (TomoAiPlan & { tokenUsage: TomoTokenUsage }) | undefined {
  const manual = prompt.trim().toLowerCase().replace(/[。！？!?]+$/, "").replace(/\s+/g," ");
  const explicit = [cadReconstructionSkill.id, cadReconstructionSkill.titleEn, cadReconstructionSkill.titleZh, ...cadReconstructionSkill.triggers]
    .some(alias=>manual === alias.toLowerCase());
  if(!explicit && drawingIntent(prompt) !== "model") return undefined;
  const localized = cadReconstructionSkill.instructions.split(/^## English\s*$/m);
  const notes = (localized[zh ? 0 : 1] ?? "").split(/\r?\n/).filter(line=>line.startsWith("- ")).map(line=>line.slice(2));
  return {
    providerUsed: "local", commands: [], skillId: cadReconstructionSkill.id, tokenUsage: localUsage,
    summary: zh ? cadReconstructionSkill.titleZh : cadReconstructionSkill.titleEn,
    notes, needsDrawingInput: !explicit,
  };
}

export const BUILTIN_TOMO_SKILLS: TomoSkill[] = [
  cadReconstructionSkill,
  {
    id: "site-tod",
    name: "site-tod",
    titleEn: "15-Min TOD District",
    titleZh: "15 分钟 TOD 街区总图",
    category: "urban",
    descriptionEn:
      "Lays out a walkable transit-oriented district with mixed blocks, green corridors and a transit spine.",
    descriptionZh:
      "生成步行可达的公交导向街区：混合功能地块、绿廊与轨道脊线。",
    triggers: ["tod", "15分钟城市", "15-min city", "15min", "街区", "district", "步行", "transit", "公交", "masterplan", "总图"],
    commands: ["TodMasterplan", "ZoomExtents"],
    instructions:
      "Act as an urban designer. Balance housing, commerce, civic and green space within a 15-minute walk radius, keep block edges active, and anchor the plan on the transit spine before adding detail.",
    source: "builtin",
  },
  {
    id: "openbim-core",
    name: "openbim-core",
    titleEn: "Code-Compliant Tower Core",
    titleZh: "规范塔楼核心筒与疏散",
    category: "architecture",
    descriptionEn:
      "Plans an elevator core with stairs, service shafts and egress geometry for a tower.",
    descriptionZh: "为塔楼规划电梯核心筒、疏散楼梯、设备井与防火分区几何。",
    triggers: ["核心筒", "core", "疏散", "egress", "openbim", "bim", "塔楼", "tower", "楼梯", "stair", "电梯", "elevator"],
    commands: ["TowerCorePlan", "ZoomExtents"],
    instructions:
      "Act as an architect coordinating code compliance. Keep egress travel distance honest, separate fire compartments, and label shafts by function before drawing walls.",
    source: "builtin",
  },
  {
    id: "twisted-tower",
    name: "twisted-tower",
    titleEn: "Parametric Twisted Glass Tower",
    titleZh: "参数化扭转玻璃塔",
    category: "parametric",
    descriptionEn:
      "Generates a twisted glass tower with per-floor rotated slabs and glass PBR material in Concept view.",
    descriptionZh: "生成参数化扭转玻璃塔：逐层旋转楼板、玻璃 PBR 材质，并切换到概念视图。",
    triggers: ["扭转", "twisted", "扭塔", "twist", "玻璃塔", "glass tower", "参数化", "parametric", "塔"],
    commands: [
      "KineticOrigamiFacade",
      "SetDisplayMode Concept",
      "ZoomExtents",
    ],
    instructions:
      "Act as a parametric facade designer. Rotate each floor slab by a constant angular step, keep the glass envelope continuous, and use Concept display while iterating.",
    source: "builtin",
  },
  {
    id: "courtyard-microclimate",
    name: "courtyard-microclimate",
    titleEn: "Microclimate Solar Courtyard",
    titleZh: "建筑微气候日照庭院",
    category: "analysis",
    descriptionEn:
      "Studies a courtyard's solar access and microclimate with massing, shadow zones and a solar-radiation pass.",
    descriptionZh: "以体量、阴影区与太阳辐射计算研究庭院日照与微气候。",
    triggers: ["庭院", "courtyard", "微气候", "microclimate", "日照", "solar", "阴影", "shadow", "中庭"],
    commands: ["SolarCourtyard", "SolarRadiation", "ZoomExtents"],
    instructions:
      "Act as a building-physics analyst. Explain orientation trade-offs (winter sun vs summer shade), run the solar pass, and report the courtyard's comfortable hours.",
    source: "builtin",
  },
  {
    id: "funicular-vault",
    name: "funicular-vault",
    titleEn: "Funicular Compression Vault",
    titleZh: "推力网络拱壳找形",
    category: "analysis",
    descriptionEn:
      "Form-finds a compression-only vault with a funicular thrust network, then checks the shell.",
    descriptionZh: "用推力网络做纯受压拱壳找形，并做壳体校核。",
    triggers: ["拱壳", "vault", "拱桥", "bridge", "找形", "form-finding", "funicular", "壳体", "shell", "compression"],
    commands: ["FunicularVault", "ZoomExtents"],
    instructions:
      "Act as a structural designer. Keep the thrust line inside the section everywhere, flatten the funicular for efficiency, and state where compression governs.",
    source: "builtin",
  },
  {
    id: "concert-acoustics",
    name: "concert-acoustics",
    titleEn: "Concert Hall C80 Acoustics",
    titleZh: "音乐厅声线与清晰度分析",
    category: "analysis",
    descriptionEn:
      "Computes clarity (C80), reverberation and early reflections for a hall, with a ray-traced check.",
    descriptionZh: "计算音乐厅的清晰度 C80、混响时间与早期反射，并做声线追迹校核。",
    triggers: ["音乐厅", "concert hall", "声学", "acoustics", "c80", "混响", "reverb", "rt60", "声线", "raytrace"],
    commands: ["ConcertHall", "SabineRt60", "AuditoriumRaytrace", "ZoomExtents"],
    instructions:
      "Act as an architectural acoustician. Prefer diffusive early reflections, keep C80 above ~0 dB for music, and separate direct sound from the reverberant field.",
    source: "builtin",
  },
  {
    id: "crowd-concourse",
    name: "crowd-concourse",
    titleEn: "Transit Hub Crowd Simulation",
    titleZh: "交通枢纽人流疏散仿真",
    category: "analysis",
    descriptionEn:
      "Simulates pedestrian flow with social-force agents, audits level of service and checks egress for a transit concourse.",
    descriptionZh: "以社会力模型仿真行人流，审计服务水平 LOS 并校核疏散。",
    triggers: ["人流", "crowd", "疏散", "egress", "枢纽", "concourse", "社会力", "social force", "los", "地铁"],
    commands: ["TransitConcourse", "SocialForceCrowd", "FruinLosAudit", "ZoomExtents"],
    instructions:
      "Act as a pedestrian-flow analyst. Identify bottlenecks, keep Fruin LOS at C or better in normal peak, and target < 6 min egress time.",
    source: "builtin",
  },
  {
    id: "drafting-make2d",
    name: "drafting-make2d",
    titleEn: "Architectural Make2D & Takeoff",
    titleZh: "三视图与工程量出图",
    category: "drafting",
    descriptionEn:
      "Projects three orthographic views with Make2D, then reports area and volume for a quantity takeoff.",
    descriptionZh: "用 Make2D 生成三视图正交投影，再统计面积与体积，完成工程量清单。",
    triggers: ["出图", "make2d", "三视图", "drawing", "工程量", "takeoff", "面积", "area", "体积", "volume", "施工图"],
    commands: ["Make2D", "Area", "Volume", "ZoomExtents"],
    instructions:
      "Act as an architect producing drawings. Pick consistent view directions, hide construction geometry, and cross-check takeoff numbers against the model.",
    source: "builtin",
  },
];

// ---------------------------------------------------------------------------
// Deterministic local planner
// ---------------------------------------------------------------------------

type Template = {
  keywords: string[];
  skillId: string;
  label: string;
  lines: (dims: Dimensions) => string[];
};

type Dimensions = {
  width?: number;
  depth?: number;
  height?: number;
  radius?: number;
  floors?: number;
};

function toMeters(value: number, unit?: string): number {
  const u = (unit ?? "m").toLowerCase();
  if (u === "mm") return value / 1000;
  if (u === "cm") return value / 100;
  if (u === "ft") return value * 0.3048;
  return value;
}

/** Deterministically extracts dimensions from `12m`, `20米`, `5层`, `6-story`, `radius 8m` … */
export function parseTomoDimensions(prompt: string): Dimensions {
  const dims: Dimensions = {};
  const text = prompt ?? "";
  const radius = /radius\s*[:=]?\s*(\d+(?:\.\d+)?)\s*(mm|cm|m|米|ft)?/i.exec(text);
  if (radius) dims.radius = toMeters(parseFloat(radius[1]!), radius[2]);
  const floors = /(\d+)\s*(?:层|floors?|stor(?:y|ies)|楼层)/i.exec(text);
  if (floors) dims.floors = Math.max(1, parseInt(floors[1]!, 10));
  const width = /(?:width|宽)\s*[:=]?\s*(\d+(?:\.\d+)?)\s*(mm|cm|m|米|ft)?/i.exec(text);
  if (width) dims.width = toMeters(parseFloat(width[1]!), width[2]);
  const depth = /(?:depth|进深|深)\s*[:=]?\s*(\d+(?:\.\d+)?)\s*(mm|cm|m|米|ft)?/i.exec(text);
  if (depth) dims.depth = toMeters(parseFloat(depth[1]!), depth[2]);
  const height = /(?:height|高)\s*[:=]?\s*(\d+(?:\.\d+)?)\s*(mm|cm|m|米|ft)?/i.exec(text);
  if (height) dims.height = toMeters(parseFloat(height[1]!), height[2]);
  if (dims.width === undefined || dims.depth === undefined) {
    // Generic "12m x 20m" / "12米×20米" footprints.
    const pair = /(\d+(?:\.\d+)?)\s*(?:m|米)\s*[x×*]\s*(\d+(?:\.\d+)?)\s*(?:m|米)/i.exec(text);
    if (pair) {
      dims.width = dims.width ?? parseFloat(pair[1]!);
      dims.depth = dims.depth ?? parseFloat(pair[2]!);
    }
  }
  return dims;
}

const fmt = (value: number): string => (Math.round(value * 100) / 100).toString();

const TEMPLATES: Template[] = [
  {
    keywords: ["扭转塔", "扭转", "twisted tower", "twist tower", "glass tower", "玻璃塔", "扭塔"],
    skillId: "twisted-tower",
    label: "Parametric twisted glass tower",
    lines: (d) => {
      const floors = d.floors ?? 24;
      const side = d.width ?? 18;
      const height = d.height ?? floors * 3.6;
      return [
        `Rectangle ${fmt(side)} ${fmt(side)}`,
        `Extrude ${fmt(height)}`,
        `// ${floors} floors, rotated slabs, glass PBR (see skill twisted-tower)`,
        "KineticOrigamiFacade",
        "SetDisplayMode Concept",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["15分钟", "15-min", "15 min", "tod", "街区", "district", "总图", "masterplan", "city"],
    skillId: "site-tod",
    label: "15-minute TOD district",
    lines: (d) => {
      const radius = d.radius ?? d.width ?? 500;
      return [
        `Circle ${fmt(radius)}`,
        "// mixed blocks + green corridors + transit spine (see skill site-tod)",
        "TodMasterplan",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["核心筒", "core", "疏散", "egress", "塔楼", "tower", "楼梯", "stair"],
    skillId: "openbim-core",
    label: "Code-compliant tower core",
    lines: (d) => {
      const side = d.width ?? 14;
      const floors = d.floors ?? 30;
      return [
        `Rectangle ${fmt(side)} ${fmt(side)}`,
        `Extrude ${fmt(floors * 3.6)}`,
        "// elevators + 2 stairs + service shafts (see skill openbim-core)",
        "TowerCorePlan",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["庭院", "courtyard", "微气候", "microclimate", "日照", "solar", "中庭", "玻璃亭", "pavilion", "亭"],
    skillId: "courtyard-microclimate",
    label: "Microclimate solar courtyard",
    lines: (d) => {
      const side = d.width ?? 24;
      const height = d.height ?? 9;
      return [
        `Rectangle ${fmt(side)} ${fmt(side)}`,
        `Extrude ${fmt(height)}`,
        "// courtyard void, solar pass (see skill courtyard-microclimate)",
        "SolarCourtyard",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["拱壳", "vault", "拱桥", "bridge", "找形", "funicular", "壳体", "shell", "折纸", "origami"],
    skillId: "funicular-vault",
    label: "Funicular compression vault",
    lines: (d) => {
      const span = d.width ?? 24;
      const rise = d.height ?? span / 4;
      return [
        `Arc ${fmt(span)} ${fmt(rise)}`,
        "// thrust network form-finding (see skill funicular-vault)",
        "FunicularVault",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["音乐厅", "concert hall", "声学", "acoustics", "混响", "rt60", "c80", "声线"],
    skillId: "concert-acoustics",
    label: "Concert hall acoustics",
    lines: (d) => {
      const width = d.width ?? 22;
      const depth = d.depth ?? 40;
      return [
        `Rectangle ${fmt(width)} ${fmt(depth)}`,
        "Extrude 18",
        "// shoebox hall; C80 / RT60 pass (see skill concert-acoustics)",
        "ConcertHall",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["人流", "crowd", "疏散仿真", "egress", "枢纽", "concourse", "社会力", "social force", "地铁"],
    skillId: "crowd-concourse",
    label: "Transit hub crowd simulation",
    lines: (d) => {
      const width = d.width ?? 60;
      const depth = d.depth ?? 30;
      return [
        `Rectangle ${fmt(width)} ${fmt(depth)}`,
        "// gates, stairs, queue lanes; LOS audit (see skill crowd-concourse)",
        "TransitConcourse",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["出图", "make2d", "三视图", "drawing", "工程量", "takeoff", "施工图"],
    skillId: "drafting-make2d",
    label: "Architectural Make2D & takeoff",
    lines: () => ["Make2D", "Area", "Volume", "ZoomExtents"],
  },
  {
    keywords: ["板楼", "slab", "住宅", "housing", "住宅楼"],
    skillId: "openbim-core",
    label: "Housing slab block",
    lines: (d) => {
      const width = d.width ?? 60;
      const depth = d.depth ?? 12;
      const floors = d.floors ?? 6;
      return [
        `Rectangle ${fmt(width)} ${fmt(depth)}`,
        `Extrude ${fmt(floors * 3)}`,
        "// repeated residential bays (see skill openbim-core)",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["商业", "retail", "commercial", "组团", "mall"],
    skillId: "site-tod",
    label: "Commercial cluster",
    lines: (d) => {
      const side = d.width ?? 40;
      return [
        `Rectangle ${fmt(side)} ${fmt(side / 2)}`,
        "Extrude 12",
        "// retail podium + active frontage (see skill site-tod)",
        "ZoomExtents",
      ];
    },
  },
  {
    keywords: ["空间句法", "space syntax", "可达性", "accessibility", "integrat"],
    skillId: "site-tod",
    label: "Space-syntax accessibility study",
    lines: () => ["// axial map + integration analysis (see skill site-tod)", "TodMasterplan", "ZoomExtents"],
  },
];

function matchTriggers(prompt: string, skills: TomoSkill[]): TomoSkill | undefined {
  const lower = prompt.toLowerCase();
  let best: TomoSkill | undefined;
  let bestScore = 0;
  for (const skill of skills) {
    let score = 0;
    for (const trigger of [...skill.triggers, skill.id, skill.name]) {
      const t = trigger.trim().toLowerCase();
      if (t && lower.includes(t)) score += t.length >= 4 ? 2 : 1;
    }
    if (score > bestScore) {
      bestScore = score;
      best = skill;
    }
  }
  return best;
}

/** Exact normalized bilingual intent mapping to a single native command. */
const INTENTS: ReadonlyArray<readonly [readonly string[], string]> = [
  [["放大所选", "缩放至选中", "缩放到选择", "zoomselected", "zoomtoselection"], "ZoomSelected"],
  [["只显示选中", "隔离所选", "隔离选择", "isolateselection"], "Isolate"],
  [["取消隔离", "unisolate"], "Unisolate"],
  [["显示全部", "showall"], "Show"],
  [["缩放到全部", "zoomextents"], "ZoomExtents"],
  [["查看所选信息", "what"], "What"],
];

// A keyword in a longer sentence is not permission to build its example.
// Match the entire example name (optionally with a size / floor count).
const createExample = /^(?:please )?(?:build|make|create|draw|generate) (?:an? )?|^请?(?:画|做|生成|创建|建)(?:一个)?/i;
function exampleName(text:string) {
  return text.toLowerCase().replace(/[。.!！]+$/, "").trim()
    .replace(createExample, "")
    .replace(/^(?:\d+(?:\.\d+)?\s*(?:m\b|米|层)|(?:\d+|one|two|three|four|five|six|seven|eight|nine|ten)-floor)\s*/, "");
}

function clarify(text:string):TomoAiPlan {
  const summary=/[\u4e00-\u9fff]/.test(text)
    ? "未生成命令。请明确建模对象和尺寸，或直接选择示例。"
    : "No commands generated. Specify the object and dimensions or select an example.";
  return {providerUsed:"local",commands:[],summary,notes:[]};
}

const massingExample = /^(?:create a schematic massing|创建示意体块)[。.!！]?$/i;

/**
 * Deterministic local planner (no network, no `Math.random()`): matches ZH/EN
 * prompts and custom `SKILL.md` triggers, parses dimensions, and emits
 * executable command lines.
 */
export function planTomoAiLocal(prompt: string, skills: TomoSkill[] = []): TomoAiPlan {
  return {...localPlan(prompt, skills), tokenUsage: localUsage};
}

function localPlan(prompt: string, skills: TomoSkill[]): TomoAiPlan {
  const text = (prompt ?? "").trim();
  const workflow = planCadReconstructionWorkflow(text);
  if(workflow) return workflow;
  const notice = drawingInputNotice(text, /[\u4e00-\u9fff]/.test(text));
  if (notice) return { providerUsed:"local", needsDrawingInput:true, commands:[], summary:notice, notes:[notice] };
  if (/[?？]/.test(text)) return clarify(text);
  if (asksToMove(text)) {
    const help = moveHelpFor(text);
    return { providerUsed:"local", commands:[], summary:help, notes:[help] };
  }
  const allSkills = [...BUILTIN_TOMO_SKILLS, ...skills];
  const dims = parseTomoDimensions(text);
  const notes: string[] = [];
  if (dims.width !== undefined) notes.push(`Parsed width: ${fmt(dims.width)} m.`);
  if (dims.depth !== undefined) notes.push(`Parsed depth: ${fmt(dims.depth)} m.`);
  if (dims.height !== undefined) notes.push(`Parsed height: ${fmt(dims.height)} m.`);
  if (dims.radius !== undefined) notes.push(`Parsed radius: ${fmt(dims.radius)} m.`);
  if (dims.floors !== undefined) notes.push(`Parsed floors: ${dims.floors}.`);

  if (!text) {
    return {
      summary: "Empty prompt — describe what to model (ZH or EN) to get a plan.",
      providerUsed: "local",
      commands: [],
      notes: ["No prompt given."],
    };
  }

  const name = exampleName(text);
  const custom = skills.find(s => s.source === "imported" &&
    [s.id,s.name,...s.triggers].some(t => t.trim() && t.trim().toLowerCase() === name));
  const customPlan = custom ? planFromSkill(custom, dims) : undefined;

  // Exact normalized bilingual intent mapping to a single native command.
  const intent = text
    .replace(/^请\s*/, "")
    .replace(/\s+/g, "")
    .replace(/[。！？!?.,，、；;：:]+$/, "")
    .toLowerCase();
  for (const [keys, command] of INTENTS) {
    if (keys.some((k) => k === intent)) {
      return customPlan ?? {
        providerUsed: "local",
        commands: [command],
        summary: text,
        notes: [],
      };
    }
  }

  const box = simpleBoxIntent(text);
  if (box) {
    const zh = /[\u4e00-\u9fff]/.test(text);
    if (box.kind === "needs-dimensions") {
      const notice = simpleBoxDimensionHint(zh);
      return {providerUsed:"local",needsBoxDimensions:true,commands:[],summary:notice,notes:[]};
    }
    const {width,depth,height}=box.dimensions;
    return {providerUsed:"local",
      commands:[`Box Width=${width} Depth=${depth} Height=${height}`],
      summary:zh ? "单个长方体（按给定尺寸）" : "One box at the stated dimensions",
      notes:[zh ? `宽 ${width} 米 · 进深 ${depth} 米 · 高 ${height} 米`
        : `Width ${width} m · depth ${depth} m · height ${height} m`]};
  }

  if (customPlan) return customPlan;
  const template = TEMPLATES.find(t => name === "demo:" + t.skillId ||
    (createExample.test(text) && t.keywords.includes(name) && name !== "drawing" && name !== "integrat") ||
    (t.skillId === "twisted-tower" && /^(?:扭转玻璃塔楼|扭转塔楼|twisted glass tower)$/.test(name)) ||
    (t.skillId === "site-tod" && name === "15分钟城市") ||
    (t.skillId === "funicular-vault" && name === "arch bridge") ||
    (t.skillId === "concert-acoustics" && name === "concert hall acoustics") ||
    (t.skillId === "drafting-make2d" && /^(?:出施工图|从模型生成施工图|make2d from model to pdf)$/.test(name)));
  if (template) {
    const skill = allSkills.find((s) => s.id === template.skillId);
    const plan: TomoAiPlan = {
      summary: `${template.label}${skill ? ` (${skill.titleZh} / ${skill.titleEn})` : ""}`,
      providerUsed: "local",
      skillId: template.skillId,
      commands: template.lines(dims),
      notes: [...notes, "Generated by the deterministic local planner."],
    };
    return plan;
  }

  if (!massingExample.test(text)) return clarify(text);
  return {
    summary: "Schematic massing example (12 × 12 × 3 m)",
    providerUsed: "local",
    commands: ["Box Width=12 Depth=12 Height=3", "ZoomExtents"],
    notes: [],
  };
}

function planFromSkill(skill: TomoSkill, dims: Dimensions): TomoAiPlan {
  const commands = skill.commands.length
    ? skill.commands.map((line) =>
        line.replace(/\$\{?width\}?/gi, fmt(dims.width ?? 12)).replace(/\$\{?height\}?/gi, fmt(dims.height ?? 3)),
      )
    : [`// ${skill.name}: no executable commands in SKILL.md`];
  return {
    summary: `${skill.titleZh || skill.titleEn || skill.name}`,
    providerUsed: "local",
    skillId: skill.id,
    commands,
    notes: [skill.descriptionZh || skill.descriptionEn || "Imported SKILL.md matched by trigger."],
  };
}

// ---------------------------------------------------------------------------
// Live BYOK multi-provider execution
// ---------------------------------------------------------------------------

const SYSTEM_PROMPT = `You are TOMO AI, the CAD copilot inside TOMO3D (a Rhino-like modeler built on three.js).
Reply with executable command lines for the Rhino-style command line, one command per line, e.g.:
Rectangle 12 8
Extrude 3
Move 0,0,0 10,0,0
Sphere 5
SetDisplayMode Concept
ZoomExtents

Rules:
- First token is the command name; arguments follow separated by spaces (width depth height, points as x,y,z).
- Use ';' to chain a macro on one line only when necessary.
- Put short comments on their own lines starting with '//'.
- Available commands include: Rectangle, Circle, Arc, Polygon, Polyline, Extrude, PushPull, Move, Rotate, Scale, Mirror, Copy, Array, BooleanUnion, BooleanDifference, Sphere, Box, Cylinder, Cone, Torus, Make2D, Area, Volume, SetDisplayMode (Wireframe|Shaded|Concept|Rendered|Ghosted), ZoomExtents, and built-in commands TodMasterplan, TowerCorePlan, KineticOrigamiFacade, SolarCourtyard, FunicularVault, ConcertHall, TransitConcourse.
- Keep the plan buildable in under ~15 commands. No prose outside comments.`;

function extractCommands(text: string): string[] {
  const commands: string[] = [];
  const fence = /```[^\n`]*\n([\s\S]*?)```/g;
  let match: RegExpExecArray | null;
  let sawFence = false;
  while ((match = fence.exec(text))) {
    sawFence = true;
    pushCommandLines(match[1] ?? "", commands);
  }
  if (!sawFence) pushCommandLines(text, commands);
  return commands;
}

const KNOWN_COMMAND =
  /^(?:[A-Z][A-Za-z0-9]*|Set[A-Z][A-Za-z]+)$/;

function pushCommandLines(block: string, commands: string[]): void {
  for (const raw of block.split("\n")) {
    const line = raw.trim().replace(/^[-*]\s+/, "").replace(/^`+|`+$/g, "");
    if (!line || line.startsWith("#") || line.startsWith("//")) continue;
    const first = line.split(/\s+/)[0] ?? "";
    if (!KNOWN_COMMAND.test(first)) continue;
    if (!commands.includes(line)) commands.push(line);
  }
}

async function callOpenAiCompatible(
  config: TomoAiProviderConfig,
  system: string,
  user: string,
  recordUsage: (data: unknown) => void,
): Promise<string> {
  const headers: Record<string, string> = { "Content-Type": "application/json" };
  if (config.apiKey) headers.Authorization = `Bearer ${config.apiKey}`;
  const res = await fetch(`${config.baseUrl.replace(/\/+$/, "")}/chat/completions`, {
    method: "POST", redirect:"error", credentials:"omit", referrerPolicy:"no-referrer",
    headers,
    body: JSON.stringify({
      model: config.model,
      temperature: 0.2,
      messages: [
        { role: "system", content: system },
        { role: "user", content: user },
      ],
    }),
  });
  if (!res.ok) throw new Error("provider unavailable");
  const data = (await res.json()) as {
    choices?: Array<{ message?: { content?: string | null } }>;
  };
  recordUsage(data);
  const content = data.choices?.[0]?.message?.content ?? "";
  if (!content.trim()) throw new Error("provider returned an empty completion");
  return content;
}

async function callGemini(config: TomoAiProviderConfig, system: string, user: string, recordUsage: (data: unknown) => void): Promise<string> {
  const base = config.baseUrl.replace(/\/+$/, "");
  const model = config.model.replace(/^models\//, "");
  // The key travels in a header, never in the URL.
  const res = await fetch(`${base}/models/${encodeURIComponent(model)}:generateContent`, {
    method: "POST", redirect:"error", credentials:"omit", referrerPolicy:"no-referrer",
    headers: {
      "Content-Type": "application/json",
      "x-goog-api-key": config.apiKey,
    },
    body: JSON.stringify({
      systemInstruction: { parts: [{ text: system }] },
      contents: [{ role: "user", parts: [{ text: user }] }],
      generationConfig: { temperature: 0.2 },
    }),
  });
  if (!res.ok) throw new Error("provider unavailable");
  const data = (await res.json()) as {
    candidates?: Array<{ content?: { parts?: Array<{ text?: string }> } }>;
  };
  recordUsage(data);
  const text = (data.candidates?.[0]?.content?.parts ?? []).map((p) => p.text ?? "").join("");
  if (!text.trim()) throw new Error("provider returned an empty completion");
  return text;
}

async function callAnthropic(config: TomoAiProviderConfig, system: string, user: string, recordUsage: (data: unknown) => void): Promise<string> {
  const res = await fetch(`${config.baseUrl.replace(/\/+$/, "")}/v1/messages`, {
    method: "POST", redirect:"error", credentials:"omit", referrerPolicy:"no-referrer",
    headers: {
      "Content-Type": "application/json",
      "x-api-key": config.apiKey,
      "anthropic-version": "2023-06-01",
    },
    body: JSON.stringify({
      model: config.model,
      max_tokens: 1024,
      temperature: 0.2,
      system,
      messages: [{ role: "user", content: user }],
    }),
  });
  if (!res.ok) throw new Error("provider unavailable");
  const data = (await res.json()) as { content?: Array<{ type?: string; text?: string }> };
  recordUsage(data);
  const text = (data.content ?? [])
    .filter((block) => block.type === "text")
    .map((block) => block.text ?? "")
    .join("");
  if (!text.trim()) throw new Error("provider returned an empty completion");
  return text;
}

/**
 * Produces a TOMO AI plan. The `local` provider (or a key-requiring provider
 * without a key) uses the deterministic planner; otherwise the selected
 * provider's REST API is called, falling back to the local planner on any
 * network/auth failure with `usedFallback: true` and a diagnostic note.
 */
export async function generateTomoAiPlan(
  prompt: string,
  config: TomoAiProviderConfig,
  skills: TomoSkill[] = [],
  _sceneSummary?: string,
  approve?: (recipient:string) => boolean,
): Promise<TomoAiPlan> {
  const provider = config.provider;
  const meta = TOMO_AI_PROVIDERS[provider];
  const local = planTomoAiLocal(prompt, skills);
  if (!local.commands.length || provider === "local" || simpleBoxIntent(prompt)) return local;
  if (meta.requiresKey && !config.apiKey.trim()) {
    return {
      ...local,
      providerUsed: provider,
      usedFallback: true,
      notes: [...local.notes, `${meta.labelZh}: missing API key — used the local planner instead.`],
    };
  }

  const allSkills = [...BUILTIN_TOMO_SKILLS, ...skills];
  const target = destination(config.baseUrl);
  if (!target || (config.apiKey && !bound(config))) return local;
  const request = {...config,baseUrl:target,apiKey:config.apiKey.trim()};
  if (!approve?.(target) || (request.apiKey && !bound(config))) return local;
  const user = "User request: " + prompt;

  // Request-scoped, including a remote attempt followed by local fallback.
  let tokenUsage = providerUsage(provider);
  const recordUsage = (data: unknown) => { tokenUsage = providerUsage(provider, data); };
  try {
    let text: string;
    if (provider === "gemini") text = await callGemini(request, SYSTEM_PROMPT, user, recordUsage);
    else if (provider === "anthropic") text = await callAnthropic(request, SYSTEM_PROMPT, user, recordUsage);
    else text = await callOpenAiCompatible(request, SYSTEM_PROMPT, user, recordUsage);

    if (request.apiKey && !bound(config)) return {...local, tokenUsage};
    const commands = extractCommands(text);
    if (!commands.length) throw new Error("no executable command lines found in the response");
    if (massingExample.test(prompt.trim())) {
      if (commands.length !== 1) throw new Error("Expected one massing box");
      const box = simpleBoxIntent(commands[0].replace(/(Width|Depth|Height)=([0-9.]+)(?=\s|$)/g,"$1=$2 m"));
      if (box?.kind !== "ready") throw new Error("Invalid massing box");
      const {width,depth,height}=box.dimensions;
      commands.splice(0,1,`Box Width=${width} Depth=${depth} Height=${height}`,"ZoomExtents");
    }
    const matched = matchTriggers(prompt, allSkills);
    return {
      tokenUsage,
      summary: `${meta.labelEn} plan for: ${prompt.trim().slice(0, 80)}`,
      providerUsed: provider,
      skillId: matched?.id,
      commands,
      notes: ["Generated by the live provider; review before running."],
    };
  } catch {
    return {
      ...local,
      tokenUsage,
      providerUsed: provider,
      usedFallback: true,
      notes: [...local.notes, `${meta.labelZh}: request failed — fell back to the local planner.`],
    };
  }
}
