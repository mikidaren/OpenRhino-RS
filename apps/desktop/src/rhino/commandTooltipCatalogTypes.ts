export type CommandTooltipTier = "P0" | "P1" | "P2";

export interface CommandTooltipText {
  definition: string;
  uses: string;
  steps: readonly string[];
}

export interface CommandTooltipEntry {
  command: string;
  aliases: readonly string[];
  category: string;
  tier: CommandTooltipTier;
  zh: CommandTooltipText;
  en: CommandTooltipText;
}
