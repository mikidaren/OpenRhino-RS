"""Explicit public STEP / native source fixture bundle; never inserts generated expected outputs."""
import argparse,json,hashlib
from pathlib import Path
def main():
 ap=argparse.ArgumentParser();ap.add_argument('--repo',required=True,type=Path);ap.add_argument('--out',required=True,type=Path);ap.add_argument('--step-dir',action='append',default=[]);ap.add_argument('--checkpoint',action='append',default=[]);o=ap.parse_args();steps=[];checkpoints=[];m={}
 def add(dst,label,p):
  raw=p.read_bytes();assert label not in m;dst.append({'name':label,'text':raw.decode('utf-8')});m[label]={'bytes':len(raw),'sha256':hashlib.sha256(raw).hexdigest()}
 for p in sorted((o.repo/'crates/tomo-nurbs/src/brep/v2/fixtures').glob('*.stp')):
  add(steps,'repo/'+p.name,p)
 for s in o.step_dir:
  name,path=s.split(':',1);base=Path(path)
  for p in sorted(x for x in base.rglob('*')if x.is_file() and x.suffix.lower() in ('.step','.stp')):
   add(steps,name+'/'+str(p.relative_to(base)),p)
 for s in o.checkpoint:
  name,path=s.split(':',1);add(checkpoints,name,Path(path))
 o.out.write_text(json.dumps({'steps':steps,'checkpoints':checkpoints},ensure_ascii=False));o.out.with_suffix('.manifest.json').write_text(json.dumps(m,indent=2))
 print('source records',len(steps),len(checkpoints))
if __name__=='__main__':main()
