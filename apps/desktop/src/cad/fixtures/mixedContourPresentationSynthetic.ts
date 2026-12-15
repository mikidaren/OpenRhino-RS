import {buildMixedCadContourEvidence} from "../mixedCadContourEvidence";
import type {MixedCadRecord} from "../mixedCadCalibrationSource";
import type {P3} from "../mixedContourGeometry";
const xyz=(x:number,y:number):P3=>[x,y,500];
const line=(ordinal:number,start:P3,end:P3):MixedCadRecord=>({kind:"LINE",ordinal,layer:"PLAN",start,end});
const arc=(ordinal:number,center:P3,radius:number,startDegrees:number,endDegrees:number):MixedCadRecord=>
  ({kind:"ARC",ordinal,layer:"PLAN",center,radius,startDegrees,endDegrees});

export function syntheticMixedContourPresentation(note="SYNTHETIC no instructions"){
  return buildMixedCadContourEvidence([
    line(1,xyz(0,0),xyz(6000,0)),arc(2,xyz(6000,2000),2000,270,90),
    line(3,xyz(6000,4000),xyz(0,4000)),line(4,xyz(0,4000),xyz(0,0)),
    arc(5,xyz(2000,2000),500,0,180),arc(6,xyz(2000,2000),500,180,360),
    line(7,xyz(10000,0),xyz(12000,0)),line(8,xyz(12000,0),xyz(12000,2000)),
    line(9,xyz(12000,2000),xyz(10000,2000)),line(10,xyz(10000,2000),xyz(10000,0)),
    {kind:"TEXT",ordinal:11,layer:"PLAN",insertion:xyz(1000,1000),value:note,height:250,rotation:0},
  ],{rawLength:6000,knownMetres:6,metresPerRawUnit:.001});
}
