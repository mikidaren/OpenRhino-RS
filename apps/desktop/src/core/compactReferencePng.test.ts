import {expect,it} from "vitest";
import {compactReferencePng} from "./compactReferencePng";
import {inspectReferenceImageBytes} from "./referenceImage";
it("retains valid native PNG dimensions without enlarging a compressed raster",async()=>{
 const bytes=Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAIAAAADCAIAAAA2iEnWAAAAFElEQVR4nGMU1MthYGBgYmBgQFAADKoAsb9Ufu8AAAAASUVORK5CYII="),c=>c.charCodeAt(0));
 const compact=await compactReferencePng(bytes);
 expect(compact.length).toBeLessThanOrEqual(bytes.length);
 expect(inspectReferenceImageBytes(compact)).toEqual(inspectReferenceImageBytes(bytes));
});
