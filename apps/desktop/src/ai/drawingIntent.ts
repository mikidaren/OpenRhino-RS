// This planner receives text, not drawing entities. Match a drawing as INPUT
// plus a reconstruction request, not a file extension or export verb alone.
export function drawingInputNotice(prompt: string, zh: boolean): string | null {
  const text = prompt.toLowerCase().replace(/\s+/g, " ");
  const compact = text.replace(/\s/g, "");
  const source = /施工图|工程图|图纸|平立?剖|平面图|立面图|剖面图|底图|按图|照图|cad图|pdf|dwg|dxf/.exec(compact);
  const fromDrawing = source && (
    /建模|还模|翻模|重建|还原|复原|转(?:换)?(?:成|为)?(?:3d|三维|模型)|(?:建|生成|搭|做|提取).{0,16}(?:模型|三维|3d|墙|柱|楼板|建筑|楼|塔|体块)/.test(compact.slice(source.index+source[0].length)) ||
    /(?:还模|建模|还原|重建).{0,24}(?:依据|根据|参照|按|用|从).{0,12}$/.test(compact.slice(0,source.index))
  );
  const sheet = /\b(?:pdf|dwg|dxf|floor plans?|drawings?|blueprints?|plans? and sections?)\b/.exec(text);
  const fromSheet = sheet && (
    /\b(?:reconstruct|rebuild|model|build)\b.{0,80}\b(?:from|using|based on)\b/.test(text.slice(0,sheet.index)) ||
    /\b(?:reconstruct|rebuild|build|model the|(?:to|into|create|generate|make) (?:a )?(?:3d|model|walls?))\b/.test(text.slice(sheet.index+sheet[0].length))
  );
  if (!fromDrawing && !fromSheet) return null;
  return zh
    ? "当前规划器不能读取图纸。请先核对图纸来源、单位、平剖对应关系和楼层及洞口标高，再按已确认的尺寸分步建模。未生成命令，也未发送请求。"
    : "This planner cannot read drawings. Verify drawing sources, units, plan-to-section alignment, floor levels and opening heights before modeling manually. No commands generated or request sent.";
}
