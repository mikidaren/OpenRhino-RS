/** This option is prose, not a positional CAD token. Keep the documented
 * quoted form intact without changing other commands' legacy tokenization. */
export function tomoAiCommandPrompt(rawArgs:string,parsed:string):string|null {
  const text=rawArgs.trim();
  const start=/^(?:Prompt|Text|Description)\s*=\s*(["'])/i.exec(text);
  if(!start)return parsed;
  const content=text.slice(start[0].length);
  if(!content.endsWith(start[1]!))return null;
  return content.slice(0,-1);
}
