import { expect, it } from "vitest";
import { createMarqueeSkyClock } from "./marqueeSkyClock";

it("holds the decorative phase then resumes without a jump, including a second drag", () => {
  const time = createMarqueeSkyClock();
  expect(time(100,false)).toBe(100);
  expect(time(200,true)).toBe(200);
  expect(time(2000,true)).toBe(200);
  expect(time(3000,false)).toBe(200);
  expect(time(3100,false)).toBe(300);
  expect(time(3200,true)).toBe(400);
  expect(time(3400,false)).toBe(400);
  expect(time(3420,false)).toBe(420);
});
