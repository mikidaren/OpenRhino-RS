import type { ExperimentResult } from "./contributions";
import type { PluginCommandHandler } from "./sdk";
import type { ParameterSchema, ParameterSpec } from "./parameters";

export type StudySink = (result: ExperimentResult) => void;
export type RunStudy = (command: string, raw: string, options: Record<string, string>, sink: StudySink) => Promise<boolean>;

/** Keep legacy aliases and parsing, while sharing the solver's defaults with the form. */
export function study<T extends Record<string, number | boolean | null>>(
  defaults: T,
  run: (input: Parameters<PluginCommandHandler>[0], defaults: T) => ReturnType<PluginCommandHandler>,
) {
  const fields: ParameterSchema = Object.fromEntries(Object.entries(defaults).map(([key, value]): [string, ParameterSpec] =>
    [key, typeof value === "boolean" ? { type: "boolean", default: value } : { type: "number", default: value ?? undefined }]));
  const handler: PluginCommandHandler = input => run(input, defaults);
  return { schema: {}, fields, handler };
}
