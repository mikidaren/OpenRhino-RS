import type { EvalDiagnostic } from "../../types/blueprint";

type Entry = Pick<EvalDiagnostic, "node_id" | "message"> & Partial<Pick<EvalDiagnostic, "severity">>;

// Keep legacy/unknown diagnostics visible as errors, and aggregate once per
// evaluation rather than filtering the full diagnostic list for each node.
export function nodeDiagnostics(entries: readonly Entry[]) {
  const groups = new Map<string, { errors: string[]; warnings: string[] }>();
  for (const d of entries) {
    if (!d.node_id) continue;
    const group = groups.get(d.node_id) ?? { errors: [], warnings: [] };
    const severity = d.severity?.trim().toLowerCase();
    const warningsOnly = severity === "warning" || severity === "warn";
    (warningsOnly ? group.warnings : group.errors).push(d.message);
    groups.set(d.node_id, group);
  }
  const badges = new Map<string, { error: boolean; title: string }>();
  for (const [id, group] of groups) {
    badges.set(id, {
      error: group.errors.length > 0,
      title: [...group.errors, ...group.warnings].join("\n"),
    });
  }
  return badges;
}
