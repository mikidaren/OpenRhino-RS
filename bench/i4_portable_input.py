"""Create proof input from actual native CLI fixture checkpoints (not approximations)."""
from pathlib import Path
import sys,json,struct
p=Path(sys.argv[1]);out=Path(sys.argv[2])
specs=[
 ('ellipse','ellipse',{'spacing_m':12,'phase_m':0}),
 ('sphere','sphere',{'spacing_m':15,'phase_m':0}),
 ('cone','cone',None),
 ('round-void','round-void',{'spacing_m':6,'phase_m':3}),
 ('direction','direction',{'spacing_m':3,'phase_m':1.5,'direction':[3,4]}),
 ('tilted-roof','tilted-roof',None),
 ('weighted-roof','weighted-roof',None),
 ('background','cut',{'spacing_m':.5,'phase_m':.25})]
cases=[]
for name,body,hatch in specs:
 f=p/(name+'-source.json')
 if not f.exists():continue
 r={'name':name,'body':body,'checkpoint':f.read_text(),'plane':json.loads((p/(name+'-plane.json')).read_text()),'formats':[x for x in ['dxf','svg']if (p/(name+'.'+x)).exists()],'background':name=='background'}
 if hatch:r['hatch']=hatch
 cases.append(r)
out.write_text(json.dumps(cases))
if len(sys.argv)>3:
 b=Path(sys.argv[3]).read_bytes();i=0;records={}
 while i<len(b):
  n,=struct.unpack_from('<Q',b,i);i+=8;k=b[i:i+n].decode();i+=n;n,=struct.unpack_from('<Q',b,i);i+=8;records[k]=b[i:i+n];i+=n
 for r in cases:
  for ext in r['formats']:assert records[r['name']+':'+ext]==(p/(r['name']+'.'+ext)).read_bytes(),(r['name'],ext)
 print('verified',len(records),'frames',sum(len(r['formats'])for r in cases),'actual CLI drawing bytes matched')
