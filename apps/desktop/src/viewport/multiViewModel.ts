import { Group } from "three";

/** Only camera-independent model objects belong in this group. No model
 * transforms may change during the synchronous pane loop. Camera-facing
 * widgets and animated objects must remain separate scene siblings. */
export class MultiViewModel extends Group {
  private batch: "idle" | "first" | "reuse" = "idle";

  private lastStaticFrame?: object;

  /** Detach a suffix in one splice, rather than THREE.clear/remove doing
   * indexOf + splice for each child. Keep parent pointers and events intact. */
  detachRootsFrom(start: number) {
    const detached = this.children.splice(start);
    for (const object of detached) {
      object.parent = null;
      object.dispatchEvent({type:"removed"});
      this.dispatchEvent({type:"childremoved",child:object});
    }
    return detached;
  }

  /** Pass the same key only while the model and its ancestors have fixed
   * transforms. Normal renders, picking and failed batches break reuse. */
  renderViews<T>(views: readonly T[], render: (view: T) => void, staticKey?: object): void {
    this.batch = staticKey && staticKey === this.lastStaticFrame ? "reuse" : "first";
    this.lastStaticFrame = undefined;
    try {
      for (const view of views) render(view);
      if (this.batch === "reuse") this.lastStaticFrame = staticKey;
    } finally {
      this.batch = "idle";
    }
  }

  override updateMatrixWorld(force?: boolean): void {
    if (this.batch === "reuse") return;
    this.lastStaticFrame = undefined;
    super.updateMatrixWorld(force);
    if (this.batch === "first") this.batch = "reuse";
  }
}
