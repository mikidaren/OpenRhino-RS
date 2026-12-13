import { Group } from "three";

/** Only camera-independent model objects belong in this group. No model
 * transforms may change during the synchronous pane loop. Camera-facing
 * widgets and animated objects must remain separate scene siblings. */
export class MultiViewModel extends Group {
  private batch: "idle" | "first" | "reuse" = "idle";

  renderViews<T>(views: readonly T[], render: (view: T) => void): void {
    this.batch = "first";
    try {
      for (const view of views) render(view);
    } finally {
      this.batch = "idle";
    }
  }

  override updateMatrixWorld(force?: boolean): void {
    if (this.batch === "reuse") return;
    super.updateMatrixWorld(force);
    if (this.batch === "first") this.batch = "reuse";
  }
}
