export function retainedExportNotice(zh:boolean):string {
  return zh
    ? "此导出不包含只读 DXF 参照，已停止导出。请先保存工程，保留模型和参照。要导出 DXF 几何，可在另一工程中把原 DXF 按普通方式导入为可编辑对象，再导出。"
    : "Export stopped because this format cannot include read-only DXF references. Save this project to keep the model and references. To export the DXF geometry, import the original DXF as editable geometry in a separate project, then export from there.";
}
