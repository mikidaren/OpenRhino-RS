import { Color } from "three";
import { expect,it } from "vitest";
import { referenceStrokeContrast } from "./referenceStrokeContrast";
it("keeps saved color and colored CAD unchanged, adapting only low-contrast neutrals",()=>{
  const white=new Color("#ffffff"), red=new Color("#fa5555"), black=new Color("#18191a");
  expect(referenceStrokeContrast(white,new Color("#f6f1e6"),true).getHexString()).toBe("1a202c");
  expect(referenceStrokeContrast(white,new Color("#202830"),true)).toBe(white);
  expect(referenceStrokeContrast(black,new Color("#0f1720"),true).getHexString()).toBe("f8f9fb");
  expect(referenceStrokeContrast(red,new Color("#ed6655"),false)).toBe(red);
  expect(white.getHexString()).toBe("ffffff");
});
