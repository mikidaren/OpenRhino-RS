/** This classifier only decides when real source evidence is required. A
 * read-only request must not become either geometry or a modeling candidate. */
export function drawingIntent(prompt:string):"model"|"read"|null {
  if(usesLocalDrawingCandidate(prompt)) return "model";
  const text=prompt.toLowerCase().replace(/\s+/g," ").trim();
  const compact=text.replace(/\s/g,"");
  const noModel=/(?:不要|别|不用|无需|不需要)(?:再|进行)?(?:建模|造型|生成|创建)/.test(compact) ||
    /\b(?:do not|don't|no need to|without) (?:model|build|generate|create)\b/.test(text);
  const zhSources=compact.matchAll(/施工图|工程图|图纸|平立?剖|平面图|立面图|剖面图|底图|按图|照图|cad图|cad文件|pdf|dwg|dxf/g);
  let read=false;
  for(const source of zhSources){
    const before=compact.slice(Math.max(0,source.index-64),source.index);
    const after=compact.slice(source.index+source[0].length,source.index+source[0].length+64);
    const from=/(?:从|依据|根据|参照|按照|用|使用|照着|按).{0,12}$/.test(before) || /^(?:按图|照图)$/.test(source[0]);
    if(/建模|还模|翻模|重建|还原|复原|转(?:换)?(?:成|为)?(?:3d|三维|模型)|(?:建|生成|搭|做).{0,16}(?:模型|三维|3d|墙|柱|楼板|建筑|楼|塔|体块)/.test(after) ||
      (from && /(?:还模|建模|还原|重建|(?:搭建|生成).{0,12}(?:模型|三维|墙|楼))/.test(before))) return noModel ? "read" : "model";
    if(/(?:读取|识别|解析|解读|分析|测量|核对|检查|查看|读|看看).{0,12}$/.test(before) ||
       /(?:提取|量取|测量|识别|读出|读取|解析|告诉我|核对|列出).{0,16}(?:尺寸|标高|长度|长宽|单位|轴线|轮廓|数量|楼层|层高)/.test(after) ||
       /(?:尺寸|标高|长度|宽度|面积|单位|比例|层高).{0,8}(?:是多少|是多大|是什么|是多高|多长)/.test(after)) read=true;
  }
  for(const source of text.matchAll(/\b(?:pdf|dwg|dxf|cad (?:files?|drawings?)|floor plans?|site plans?|drawings?|blueprints?|plans? and sections?)\b/g)){
    const before=text.slice(Math.max(0,source.index-100),source.index);
    const after=text.slice(source.index+source[0].length,source.index+source[0].length+100);
    const from=/\b(?:use|using|from|according to|based on|with)\b[^.!?;]{0,32}$/.test(before);
    if ((from && /\b(?:reconstruct|rebuild|model|build|create|generate)\b[^.!?;]{0,55}\b(?:from|using|based on|according to)\b/.test(before)) ||
      /\b(?:reconstruct|rebuild|build|model the|(?:to|into|create|generate|make) (?:a )?(?:3d|model|walls?))\b/.test(after) ||
      (from && /\b(?:to|and) (?:generate|create|model|make|build|produce)\b/.test(after))) return noModel ? "read" : "model";
    if(/\b(?:read|interpret|inspect|analy[sz]e|look at|review|measure|extract(?:\s+[^.!?;]{0,25}\s+from)?)\b[^.!?;]{0,40}$/.test(before) ||
      /\b(?:extract|tell me|measure|list|get|identify|what are|calculate)\b[^.!?;]{0,42}\b(?:dimensions?|measurements?|size|height|width|length|levels?|scale|units?)\b/.test(after)) read=true;
  }
  return read?"read":null;
}

export function drawingInputNotice(prompt: string, zh: boolean): string | null {
  if(!drawingIntent(prompt)) return null;
  return zh
    ? "当前规划器不能读取图纸。请先核对图纸来源、单位、平剖对应关系和楼层及洞口标高，再按已确认的尺寸分步建模。未生成命令，也未发送请求。"
    : "This planner cannot read drawings. Verify drawing sources, units, plan-to-section alignment, floor levels and opening heights before modeling manually. No commands generated or request sent.";
}

/** The pilot acts only on the currently selected DXF source. A request
 * naming another format, a file, or a building type must not adopt it. */
export function usesLocalDrawingCandidate(prompt:string):boolean {
  const text=prompt.toLowerCase().trim().replace(/[。!?！]$/,"");
  const zh=text.replace(/\s/g,"");
  return /^(?:请)?(?:给我)?(?:按照|根据|按)(?:所选|当前)?(?:图纸|dxf轮廓|轮廓)(?:进行)?建模$/.test(zh) ||
    /^(?:please )?(?:model|build) (?:from|using) (?:the )?selected (?:dxf )?(?:contour|profile|drawing)$/.test(text);
}
