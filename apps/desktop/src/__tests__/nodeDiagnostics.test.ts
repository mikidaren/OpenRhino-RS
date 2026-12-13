import { it, expect } from "vitest";
import { nodeDiagnostics } from "../core/blueprint/nodeDiagnostics";

it("distinguishes warnings, keeps missing severity red and preserves messages", () => {
  const diagnostics = nodeDiagnostics([
    { node_id: "w", severity: "Warning", message: "截面顺序" },
    { node_id: "legacy", message: "unknown" },
    { node_id: null, severity: "error", message: "document" },
  ]);
  expect(diagnostics.get("w")).toEqual({ error: false, title: "截面顺序" });
  expect(diagnostics.get("legacy")).toEqual({ error: true, title: "unknown" });
  expect(diagnostics.size).toBe(2);
});

it("shows one error badge with both original messages regardless of order", () => {
  const warn = { node_id: "both", severity: "WARN", message: "ignored input" };
  const err = { node_id: "both", severity: "error", message: "wrong geometry" };
  for (const entries of [[warn, err], [err, warn]]) {
    expect(nodeDiagnostics(entries).get("both")).toEqual({ error: true, title: "wrong geometry\nignored input" });
  }
});
