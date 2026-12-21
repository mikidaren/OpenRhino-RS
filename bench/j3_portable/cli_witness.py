"""Production CLI cold execution of actual portable command wires and STEP bytes."""
import hashlib,json,subprocess,sys
from pathlib import Path
cli,portable,out=map(lambda x:Path(x).resolve(),sys.argv[1:4])
out.mkdir(parents=True,exist_ok=False)
d=json.loads((portable/'native.bin').read_bytes());calls=0;receipts={}
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(*args,ok=True):
 global calls
 calls+=1
 p=subprocess.run([str(cli),'kernel',*map(str,args)],capture_output=True)
 assert (p.returncode==0)==ok,(args,p.returncode,p.stderr.decode(errors='replace'))
 return json.loads(p.stdout if ok else p.stderr)
def batch(name,rev,commands,target,source=None,ok=True):
 f=out/(name+'.commands.json')
 f.write_text(json.dumps(dict(schema='tomo.cli.kernel-batch/1',expected_revision=rev,commands=commands),separators=(',',':')))
 args=['apply','--commands',f,'--checkpoint-out',target]
 if source:args+=['--checkpoint-in',source]
 result=run(*args,ok=ok)
 if not ok:assert not target.exists()
 return result
steps=negatives=0
for case,row in sorted(d.items()):
 cp=out/(case+'.json');n=len(row['commands'])
 reply=batch(case,0,row['commands'],cp)
 assert reply['revision']==n
 assert cp.read_bytes()==row['checkpoint'].encode(),(case,sha(cp))
 frozen=cp.read_bytes()
 a,b=out/(case+'-undo.json'),out/(case+'-redo.json')
 assert batch(case+'-undo',n,[dict(type='undo')]*n,a,cp)['revision']==2*n
 assert a.read_bytes()==row['cold_undo_checkpoint'].encode()
 assert batch(case+'-redo',2*n,[dict(type='redo')]*n,b,a)['revision']==3*n
 assert b.read_bytes()==row['cold_redo_checkpoint'].encode()
 for i,negative in enumerate(row['negative']):
  name=f'{case}-negative-{i}'
  batch(name,n,[negative['command']],out/(name+'.json'),cp,ok=False)
  negatives+=1
 export_cp=cp
 if case=='arrays':
  export_cp=out/'arrays-body-only.json'
  assert batch('arrays-explicit-remove-rail',n,[dict(type='remove',entity='rail')],export_cp,cp)['revision']==n+1
 for entity,schemas in row['step'].items():
  for schema,s in schemas.items():
   f=out/f'{case}-{entity}-ap{schema}.step'
   if case=='arrays':
    run('step',cp,'--body-id',entity,'--schema','ap'+schema,'--out',f,ok=False)
    assert not f.exists()
   if 'text' in s:
    run('step',export_cp,'--body-id',entity,'--schema','ap'+schema,'--out',f)
    assert f.read_bytes()==s['text'].encode(),(case,entity,schema)
    steps+=1
   else:
    run('step',export_cp,'--body-id',entity,'--schema','ap'+schema,'--out',f,ok=False)
    assert not f.exists()
 assert cp.read_bytes()==frozen
 receipts[case]={'commands':n,'checkpoint_sha256':sha(cp),'undo_sha256':sha(a),'redo_sha256':sha(b),'negative':len(row['negative'])}
print(json.dumps({'gate':True,'cli_sha256':sha(cli),'cold_processes':calls,'step_files':steps,'negative_cases':negatives,'receipts':receipts},sort_keys=True))
