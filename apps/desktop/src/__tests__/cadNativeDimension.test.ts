import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { cadDocumentToScene, lookupDimension, parseDxfText } from "../cad/tomoCad";
import { CadImportModal } from "../components/CadImportModal";

function dimension(i: number, kind: number, text: string, measured?: number) {
  const [x, y] = kind === 32 ? [3600, 0] : [3000, 4000];
  return [
    0,"DIMENSION",5,"A"+i,100,"AcDbEntity",8,"DIMS",100,"AcDbDimension",2,"*D"+i,
    10,x,20,y+500,30,0,11,x/2,21,y/2+500,31,0,70,kind,
    ...(measured === undefined ? [] : [42,measured]),1,text,3,"Standard",100,"AcDbAlignedDimension",
    13,0,23,0,33,0,14,x,24,y,34,0,...(kind === 32 ? [50,0,100,"AcDbRotatedDimension"] : []),
  ];
}

function drawing(units: number, records = [...dimension(1,32,"3500",3600), ...dimension(2,161,"<>",5000)]) {
  return [
    0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1021",9,"$INSUNITS",70,units,0,"ENDSEC",0,"SECTION",2,"BLOCKS",
    ...[1,2].flatMap(i => [
      0,"BLOCK",2,"*D"+i,70,1,10,0,20,0,30,0,
      0,"TEXT",8,"DIMS",10,0,20,500,40,120,1,i === 1 ? "3500" : "5000",
      0,"LINE",8,"DIMS",10,0,20,500,11,200,21,500,0,"ENDBLK",
    ]),
    0,"ENDSEC",0,"SECTION",2,"ENTITIES",0,"LINE",8,"0",10,0,20,0,11,3600,21,0,
    ...records,0,"ENDSEC",0,"EOF","",
  ].join("\n");
}

it("previews the source measurement separately from the override, without inserting dimension pictures", () => {
  const parsedDoc = parseDxfText(drawing(4));
  const html = renderToStaticMarkup(createElement(CadImportModal, {
    open:true, fileName:"plan.dxf", parsedDoc, zh:true, onClose:()=>{}, onConfirm:()=>{},
  }));
  expect(html).toContain("线性 1");
  expect(html).toContain("对齐 1");
  expect(html).toContain("文件值 3600 mm");
  expect(html).toContain("覆盖「3500」");
  expect(html).toContain("文件值 5000 mm");
  expect(html).toContain("默认");
  expect(html).toContain("(0,0,0) → (3000,4000,0)");
  expect(parsedDoc.entityCount).toBe(1);
  expect(parsedDoc.blocksCount).toBe(2);
  const scene = cadDocumentToScene(parsedDoc);
  expect(scene.curves).toHaveLength(1);
  expect(scene.curves[0].points[1].x).toBe(3.6);
  expect(scene.annotations).toEqual([]);
});

it("does not infer units, substitute a point distance, or treat a single space as automatic text", () => {
  const records = [...dimension(1,1," "), ...dimension(2,33,"",5000)];
  for (const units of [0,999,4.1]) {
    const doc = parseDxfText(drawing(units,records).replace(/\n/g,"\r\n"));
    const notices = doc.warnings.join("\n");
    expect(notices).toContain("未提供");
    expect(notices).toContain("隐藏");
    expect(notices).toContain("默认");
    expect(notices).toContain("5000（单位未定）");
    expect(notices).not.toContain("5000 mm");
  }
});

it("bounds notices, includes late overrides, and counts unhandled top-level types", () => {
  const records = Array.from({ length: 110 }, (_,i) => dimension(i,33,"<>",5000)).flat();
  records.push(...dimension(111,33,"NTS",5000),0,"DIMENSION",70,34,0,"DIMENSION");
  const doc = parseDxfText(drawing(4,records));
  const notices = doc.warnings.join("\n");
  expect(notices).toContain("对齐 111");
  expect(notices).toContain("另 107");
  expect(notices).toContain("跳过 2");
  expect(notices).toContain("A111");
  expect(notices).toContain("覆盖「NTS」");
  expect(doc.warnings.length).toBeLessThanOrEqual(6); // summary, four samples, undeclared layer
});

it("looks up exactly one top-level source without a scene, unit conversion or text substitution", () => {
  const dxf = drawing(4);
  expect(lookupDimension(dxf, "plan-r7", "a1")).toEqual({
    schema: "dxf-dimension-v1", suppliedRevision:"plan-r7", handle:"A1", layer:"DIMS", kind:"linear",
    units:{raw:"4", status:"declared", label:"Millimeters"},
    measurement42:{raw:"3600",status:"declared"}, text1:{raw:"3500",mode:"override"},
    wcs13:["0","0","0"], wcs14:["3600","0","0"],
  });
  const aligned = lookupDimension(drawing(0), "section-r3", "A2");
  expect(aligned).toMatchObject({
    kind:"aligned", units:{raw:"0",status:"unitless",label:null}, wcs14:["3000","4000","0"],
    measurement42:{raw:"5000"}, text1:{raw:"<>",mode:"default"},
  });
  expect(parseDxfText(dxf)).not.toHaveProperty("dimensionEvidence");
});

it("preserves suppressed, empty and literal text and missing measurement separately", () => {
  for (const [raw,mode] of [[" ","suppressed"],["","default"],["1200","override"]]) {
    const row = lookupDimension(drawing(999,dimension(1,33,raw)), "r2", "A1");
    expect(row.text1).toEqual({raw,mode});
    expect(row.measurement42).toEqual({raw:null,status:"missing"});
    expect(row.units).toEqual({raw:"999",status:"unknown",label:null});
  }
});

it("refuses missing, ambiguous, non-linear or oversized evidence requests", () => {
  const dim = dimension(1,33,"<>",5000);
  expect(() => lookupDimension(drawing(4), "", "A1")).toThrow("INVALID_REVISION");
  expect(() => lookupDimension(drawing(4), "r1", "*")).toThrow("INVALID_HANDLE");
  expect(() => lookupDimension(drawing(4), "r1", "FF")).toThrow("NOT_FOUND");
  expect(() => lookupDimension(drawing(4,[...dim,0,"LINE",5,"0a1"]), "r1", "A1")).toThrow("AMBIGUOUS");
  expect(() => lookupDimension(drawing(4,[...dim,42,5100]), "r1", "A1")).toThrow("AMBIGUOUS");
  expect(() => lookupDimension(drawing(4,dimension(1,34,"A")), "r1", "A1")).toThrow("UNSUPPORTED");
  expect(() => lookupDimension(drawing(4,dimension(1,33,"x".repeat(300))), "r1", "A1")).toThrow("TOO_LONG");
});

it("preserves missing WCS components and ignores block-only matches", () => {
  const dxf = drawing(0,[0,"DIMENSION",5,"AB",70,1,42,-1,13,123,23,0])
    .replace("9\n$INSUNITS\n70\n0\n","")
    .replace("0\nTEXT\n","0\nDIMENSION\n5\nAA\n70\n1\n");
  expect(lookupDimension(dxf, "r3", "AB")).toMatchObject({
    units:{raw:null,status:"missing",label:null}, layer:null, measurement42:{raw:"-1",status:"invalid"},
    text1:{raw:null,mode:"default"}, wcs13:["123","0",null], wcs14:[null,null,null],
  });
  expect(() => lookupDimension(dxf,"r3","AA")).toThrow("NOT_FOUND");
  expect(() => lookupDimension(dxf+dxf,"r3","AB")).toThrow("AMBIGUOUS_SECTION");
});

it("defaults to UTF-8 and never replaces bad bytes or guesses a conflicting code page", () => {
  const encode = (s: string) => new TextEncoder().encode(s);
  const dxf = drawing(4, dimension(1,33,"净高",3300));
  expect(lookupDimension(encode(dxf),"r1","A1").text1.raw).toBe("净高");
  const bad = encode(dxf);
  bad[bad.indexOf(0xe5)] = 0xff;
  expect(() => lookupDimension(bad,"r1","A1")).toThrow("INVALID_UTF8");
  const ambiguous = dxf.replace("AC1021","AC1018").replace("9\n$INSUNITS","9\n$DWGCODEPAGE\n3\nANSI_936\n9\n$INSUNITS");
  expect(() => lookupDimension(encode(ambiguous),"r1","A1")).toThrow("UNSUPPORTED_CODEPAGE");
});

// Fixed CP936 octets. Build from ASCII records, not the runtime's default text encoder.
function legacySource(version = "AC1018", page = "3\nANSI_936", label = "\xbe\xbb\xb8\xdf2100") {
  const codePage = page ? "9\n$DWGCODEPAGE\n" + page + "\n" : "";
  const dxf = drawing(4,dimension(1,33,label,2200))
    .replace("AC1021\n", version + "\n" + codePage)
    .replace("AcDbEntity\n8\nDIMS", "AcDbEntity\n8\n\xc3\xc5\xb4\xb0");
  return Uint8Array.from(dxf, c => c.charCodeAt(0));
}

it("reads CP936 only with explicit GBK and a matching legacy header", () => {
  for (const version of ["AC1009","AC1012","AC1014","AC1015","AC1018"]) {
    const bytes = legacySource(version);
    expect(() => lookupDimension(bytes,"r1","A1")).toThrow("INVALID_UTF8");
    expect(lookupDimension(bytes,"r1","A1","gbk")).toMatchObject({
      layer:"门窗", text1:{raw:"净高2100",mode:"override"},measurement42:{raw:"2200",status:"declared"},
    });
  }
});

it("refuses absent, conflicting or newer GBK declarations and visibly mixed text", () => {
  for (const bytes of [
    legacySource("AC1021"),legacySource("AC1024"),legacySource("AC1032"),legacySource(""),
    legacySource("AC1018",""), legacySource("AC1018","3\nANSI_1252"), legacySource("AC1018","1\nANSI_936"),
    legacySource("AC1018","3\nANSI_936\n9\n$DWGCODEPAGE\n3\nANSI_936"),
  ]) expect(() => lookupDimension(bytes,"r1","A1","gbk")).toThrow("UNSUPPORTED_CODEPAGE");
  const read = (label:string) => lookupDimension(legacySource(undefined,undefined,label),"r1","A1","gbk");
  expect(() => read("\xff")).toThrow("INVALID_GBK");
  expect(() => read("\xc3")).toThrow("INVALID_GBK");
  // CP936 楼 and UTF-8 ¥ share the same bytes. Reject rather than choose.
  expect(() => read("\xc2\xa5")).toThrow("AMBIGUOUS_ENCODING");
  // UTF-8 门窗 bytes are also decodable as GBK, but with a different meaning.
  expect(() => read("\xbe\xbb\xb8\xdf\xe9\x97\xa8\xe7\xaa\x97")).toThrow("AMBIGUOUS_ENCODING");
});

it("does not choose GBK from a newer file's legacy header", () => {
  const dxf = drawing(4,dimension(1,33,"净高2100",2200)).replace("AC1021","AC1024");
  const bytes = (page:string) => new TextEncoder().encode(dxf.replace("9\n$INSUNITS","9\n$DWGCODEPAGE\n3\n"+page+"\n9\n$INSUNITS"));
  expect(lookupDimension(bytes("UTF-8"),"r1","A1").text1.raw).toBe("净高2100");
  expect(lookupDimension(bytes("ANSI_936"),"r1","A1").text1.raw).toBe("净高2100");
  expect(() => lookupDimension(bytes("ANSI_936"),"r1","A1","gbk")).toThrow();
});

it("limits dual-decode rejection to returned GBK fields, not unrelated records or styles", () => {
  const query = (s:string, handle = "A1") => lookupDimension(Uint8Array.from(s,c => c.charCodeAt(0)), "r1", handle, "gbk");
  const dual = "\xc2\xa5";
  const dxf = drawing(4,[...dimension(2,33,dual,5000), ...dimension(1,33,"\xbe\xbb\xb8\xdf2100",2200)])
    .replace("AC1021", "AC1018\n9\n$DWGCODEPAGE\n3\nANSI_936")
    .replace(/Standard/g, dual);
  for (const eol of ["\n","\r\n","\r"]) {
    const source = dxf.replace(/\n/g, eol);
    expect(query(source)).toMatchObject({handle:"A1", layer:"DIMS", text1:{raw:"净高2100"}});
    expect(() => query(source,"A2")).toThrow("AMBIGUOUS_ENCODING");
  }
  expect(() => query(dxf.replace(/DIMS/g,dual))).toThrow("AMBIGUOUS_ENCODING");
  expect(() => query(dxf.replace("2200",dual))).toThrow("AMBIGUOUS_ENCODING");
  expect(() => query(dxf.replace("$INSUNITS\n70\n4","$INSUNITS\n70\n"+dual))).toThrow("AMBIGUOUS_ENCODING");
  expect(() => query(dxf.replace("A2","0A1"))).toThrow("AMBIGUOUS_HANDLE");
  expect(() => query(dxf.replace(dual,"\xff"))).toThrow("INVALID_GBK");
  expect(() => query(dxf,"A3")).toThrow("NOT_FOUND");
});

it("uses a verified DXF 2007+ format for UTF-8 even with a stale ANSI codepage", () => {
  const dxf = drawing(0, dimension(1,33,"净高",3300))
    .replace("9\n$INSUNITS","9\n$DWGCODEPAGE\n3\nANSI_936\n9\n$INSUNITS");
  const read = (src: string) => lookupDimension(new TextEncoder().encode(src), "r1", "A1");
  for (const v of ["AC1021","AC1024","AC1027","AC1032"]) {
    expect(read(dxf.replace("AC1021",v))).toMatchObject({
      units: { status:"unitless" }, text1:{raw:"净高",mode:"override"}, measurement42:{raw:"3300",status:"declared"},
    });
  }
  for (const broken of [
    dxf.replace("AC1021","AC1018"), dxf.replace("AC1021","AC9999"),
    dxf.replace("$ACADVER\n1","$ACADVER\n3"),
    dxf.replace("AC1021\n","AC1021\n9\n$ACADVER\n1\nAC1021\n"),
    dxf.replace("$DWGCODEPAGE\n3","$DWGCODEPAGE\n1"),
    dxf.replace("ANSI_936\n","ANSI_936\n9\n$DWGCODEPAGE\n3\nANSI_936\n"),
  ]) expect(() => read(broken)).toThrow("UNSUPPORTED_CODEPAGE");
});
