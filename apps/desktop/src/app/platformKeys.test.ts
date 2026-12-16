import { expect, it } from "vitest";
import { isPlatformFunctionKey } from "./platformKeys";

it.each(Array.from({ length: 12 }, (_, i) => "F"+(i+1)))("reserves %s from either key field", code => {
  expect(isPlatformFunctionKey({ key: code, code: "" })).toBe(true);
  expect(isPlatformFunctionKey({ key: "Unidentified", code })).toBe(true);
});
it.each([["f","KeyF"],["F","KeyF"],["F13","F13"],["z","KeyZ"],[",","Comma"],["Enter","Enter"]])(
  "leaves ordinary input %s unchanged", (key,code) => {
  expect(isPlatformFunctionKey({key,code})).toBe(false);
});
