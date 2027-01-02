import { expect,it } from "vitest";
import { sanitizeCommandLine, normalizePastedCommandText } from "../rhino/commandInputSanitize";
import {parseRhinoMacro} from "../rhino/macroRunner";
import {exactPropertyLayerNameV2} from "../app/exactPropertiesV2";
it("keeps literal names after the ASCII command token, including a bare value pasted at the caret",()=>{
  expect(sanitizeCommandLine("SelName Name=广场侧外缘")).toBe("SelName Name=广场侧外缘");
  expect(sanitizeCommandLine("广场侧外缘","SelName Name=")).toBe("广场侧外缘");
  expect(sanitizeCommandLine('SelName Name="南;北 1"; Scale拼音1D')).toBe('SelName Name="南;北 1"; Scale1D');
  expect(normalizePastedCommandText("SelName Name=窗框甲\r\nArray阵列")).toBe("SelName Name=窗框甲; Array");
});
it("does not turn whitespace or a new macro segment into an IME name context",()=>{
  expect(sanitizeCommandLine("  拼音Array拼音;  拼音Scale1D")).toBe("  Array;  Scale1D");
  expect(sanitizeCommandLine("拼音","SelName Name=窗框; ")).toBe("");
  expect(sanitizeCommandLine("SelName Name=窗\u202e框\u0000甲")).toBe("SelName Name=窗框甲");
});

it("preserves the exact native layer name before dispatching a pasted ChangeLayer command",()=>{
  for(const name of ["Exterior;旧","Exterior;  旧","Exterior;;旧"]){
    const command='ChangeLayer Layer="'+name+'"',prefix='ChangeLayer Layer="';
    for(const pasted of [normalizePastedCommandText(command+"\r\n"),prefix+normalizePastedCommandText(name+'"\r\n',prefix)]){
      const commands=parseRhinoMacro(pasted);
      expect(commands).toEqual([command]);
      expect(exactPropertyLayerNameV2(commands[0]!.slice("ChangeLayer ".length))).toBe(name);
    }
  }
});
it("collapses only actual macro separators, not semicolons after escaped quotes",()=>{
  const literal=String.raw`Text "beam\";\\"`;
  const other="SelName Name='甲;;乙'";
  const normalized=normalizePastedCommandText(literal+";;\r\n\r\n "+other+" # note\n ;;_SelNone;");
  expect(normalized).toBe([literal,other,"_SelNone"].join("; "));
  expect(parseRhinoMacro(normalized)).toEqual([literal,other,"SelNone"]);
});

it("keeps comment-looking text literal when a pasted value continues an open quote",()=>{
  for(const quote of ['"',"'"]){
    const prefix="ChangeLayer Layer="+quote;
    for(const name of ["Exterior; #旧","Exterior; //旧"]){
      const pasted=normalizePastedCommandText(name+quote+" # actual comment\r\n",prefix);
      const commands=parseRhinoMacro(prefix+pasted);
      expect(commands).toEqual([prefix+name+quote]);
      expect(exactPropertyLayerNameV2(commands[0]!.slice("ChangeLayer ".length))).toBe(name);
    }
  }
});
it("does not rewrite a literal newline into the name of a different object",()=>{
  for(const nl of ["\r","\n","\r\n"]){
    expect(normalizePastedCommandText('ChangeLayer Layer="Exterior;'+nl+'旧"'+nl)).toBe("");
    expect(normalizePastedCommandText('Exterior;'+nl+'#旧"'+nl,'ChangeLayer Layer="')).toBe("");
    const macro='SelName Name="Exterior; #旧"'+nl+'// next command'+nl+'SelNone';
    expect(parseRhinoMacro(normalizePastedCommandText(macro))).toEqual(['SelName Name="Exterior; #旧"',"SelNone"]);
  }
});
