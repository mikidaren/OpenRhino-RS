import { expect,it } from "vitest";
import { retainedExportNotice } from "./retainedExportNotice";
it("states why export stops and offers a route that preserves the current project",()=>{
  const en=retainedExportNotice(false), zh=retainedExportNotice(true);
  expect(en).toMatch(/Export stopped.*Save this project.*original DXF.*separate project/);
  expect(zh).toMatch(/已停止导出.*先保存工程.*在另一工程中.*原 DXF/);
});
