import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

it("scales TEXT and MTEXT height once with a uniform block insert, not standalone text", () => {
  const doc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"A",10,1000,20,2000,30,100,
    0,"TEXT",8,"0",10,2500,20,2500,30,250,40,250,50,15,1,"入口",
    0,"MTEXT",8,"0",10,3000,20,2000,30,300,40,200,50,35,1,"坡道\\P下行",
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",8,"标注",2,"A",10,6000,20,3000,30,450,41,2,42,2,43,2,50,90,
    0,"TEXT",8,"标注",10,0,20,0,30,0,40,250,1,"外部",
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  expect(cadDocumentToScene(doc).annotations).toMatchObject([
    {value:"入口",layer:"标注",insertion:{x:5,y:6,z:.75},height:.5},
    {value:"坡道\n下行",layer:"标注",insertion:{x:6,y:7,z:.85},height:.4},
    {value:"外部",height:.25},
  ]);
});

it.each([[2,1,0,0],[2,2,1,0],[2,2,0,1],[-2,-2,0,0]])("avoids guessing text height for unsupported transforms", (sx,sy,tilt,blockTilt) => {
  const doc = parseDxfText([
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"A",
    0,"TEXT",10,1,20,2,40,3,1,"T",210,tilt,220,0,230,1,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",2,"A",10,1,20,2,41,sx,42,sy,210,blockTilt,220,0,230,1,
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  expect(cadDocumentToScene(doc).annotations[0]).toMatchObject({height:3});
});
