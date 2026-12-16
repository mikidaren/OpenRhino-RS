import type { TomoAiProviderId } from "./tomoAiEngine";

/** One plan attempt, independent of whether the returned commands were usable.
 * A remote service may omit any count. Never interpret a missing field as free. */
export type TomoTokenUsage = Readonly<{
  source: "local" | "provider";
  input: number | null;
  output: number | null;
  total: number | null;
}>;

export const localUsage: TomoTokenUsage = Object.freeze({source:"local", input:0, output:0, total:0});

function count(value: unknown): number | null {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : null;
}

function record(value:unknown): Record<string,unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? value as Record<string,unknown> : {};
}

export function providerUsage(provider: TomoAiProviderId, response?: unknown): TomoTokenUsage {
  const data = record(response);
  if (provider === "gemini") {
    const u = record(data.usageMetadata);
    // Candidate output excludes thoughts and tool overhead. Keep the service total.
    return {source:"provider", input:count(u.promptTokenCount), output:count(u.candidatesTokenCount), total:count(u.totalTokenCount)};
  }
  const u = record(data.usage);
  if (provider === "anthropic") {
    const base = count(u.input_tokens);
    const reads = u.cache_read_input_tokens === undefined ? 0 : count(u.cache_read_input_tokens);
    const writes = u.cache_creation_input_tokens === undefined ? 0 : count(u.cache_creation_input_tokens);
    const input = base === null || reads === null || writes === null ? null : count(base + reads + writes);
    const output = count(u.output_tokens);
    const total = input === null || output === null ? null : count(input + output);
    return {source:"provider", input, output, total};
  }
  return {source:"provider", input:count(u.prompt_tokens), output:count(u.completion_tokens), total:count(u.total_tokens)};
}

export function tokenUsageNote(usage: TomoTokenUsage, zh: boolean): string {
  if (usage.source === "local") return zh ? "本地规划 · 0 tokens" : "Local planning · 0 tokens";
  const {input, output, total} = usage;
  const unknown = zh ? "未返回" : "not reported";
  return zh
    ? `本次 tokens：输入 ${input ?? unknown} · 输出 ${output ?? unknown} · 总计 ${total ?? unknown}`
    : `Tokens this request: input ${input ?? unknown} · output ${output ?? unknown} · total ${total ?? unknown}`;
}

