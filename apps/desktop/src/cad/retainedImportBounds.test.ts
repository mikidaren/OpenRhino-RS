import { expect,it } from "vitest";
import type { ImportBounds } from "./importArrival";
import { retainedImportBounds } from "./retainedImportBounds";
it("keeps a distant editable neighbor, along with all block placement floors",()=>{
  const reference:ImportBounds={min:[100,20,0],max:[110,30,37.4]};
  const neighbor:ImportBounds={min:[-40,-20,10],max:[-30,-10,20]};
  expect(retainedImportBounds(reference,neighbor)).toEqual({min:[-40,-20,0],max:[110,30,37.4]});
  expect(retainedImportBounds(reference,null)).toBe(reference);
  expect(retainedImportBounds(null,neighbor)).toBe(neighbor);
});
