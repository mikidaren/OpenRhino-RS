export type LeftToolbarTier = "P0" | "P1" | "P2";

export interface LeftToolbarItem {
  /** Stable identity for this position or variant, independent of its command. */
  readonly id: string;
  readonly label: string;
  readonly labelZh?: string;
  /** One-based position in the verified source toolbar. */
  readonly row: number;
  readonly col: number;
  readonly nested: boolean;
  readonly nestedGroupId?: string;
  readonly tier: LeftToolbarTier;
  /** True only after review of this precise command variant; null is unverified. */
  readonly availability: boolean | null;
  readonly command?: string;
  /** Source macro for documentation, never an executable dispatch string. */
  readonly macro?: string;
  readonly notes?: string;
}

export interface LeftToolbarGroup {
  readonly id: string;
  readonly label: string;
  readonly labelZh?: string;
  readonly columns: number;
  /** Stable item identity, not a command. Null means there is no active primary. */
  readonly primary: string | null;
  readonly items: readonly LeftToolbarItem[];
}
