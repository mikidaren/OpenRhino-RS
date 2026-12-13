import { ChunkSuspense as Suspense } from "../app/chunkRecovery";
import { useEffect, useState, type ReactElement } from "react";

/** Rendering a lazy child even with open=false starts its import.
 * After first use keep it mounted so drafts and close effects survive. */
export function DeferredPanel({ open, children }: { open: boolean; children: ReactElement }) {
  const [opened, setOpened] = useState(false);
  useEffect(() => {
    if (open) setOpened(true);
  }, [open]);
  return open || opened ? <Suspense fallback={null}>{children}</Suspense> : null;
}
