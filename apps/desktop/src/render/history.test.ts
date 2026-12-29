import { it, expect } from "vitest";
import { remember, type StillRecord } from "./history";

it("keeps only six most recent frames, without carrying a previous project into comparison", () => {
  const frame = (id: number, documentId = "house") => ({ id, documentId } as StillRecord);
  let frames: StillRecord[] = [];
  for (let i = 0; i < 9; i++) frames = remember(frames, frame(i));
  expect(frames.map(f => f.id)).toEqual([8, 7, 6, 5, 4, 3]);
  expect(remember(frames, frame(9, "office"))).toEqual([frame(9, "office")]);
});
