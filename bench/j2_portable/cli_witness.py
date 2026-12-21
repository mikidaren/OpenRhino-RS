"""Cold actual product CLI gate: no command mock, no display fallback."""
import hashlib,json,math,subprocess,sys
from fractions import Fraction as F
from pathlib import Path
cli,source5,source6,portable,out=map(lambda s:Path(s).resolve(),sys.argv[1:6])
out.mkdir(parents=True,exist_ok=False)
m5=json.loads((source5/'source-manifest.json').read_text())
m6=json.loads((source6/'source-manifest.json').read_text())
count=0
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(*args,ok=True):
 global count
 count+=1
 p=subprocess.run([str(cli),'kernel',*map(str,args)],capture_output=True,check=False)
 assert (p.returncode==0)==ok,(args,p.returncode,p.stderr.decode(errors='replace'))
 return json.loads(p.stdout if ok else p.stderr)
def xyz(p):return [p[c] for c in ('x','y','z')]
def records(path):
 d=json.loads(path.read_bytes());s=d['snapshots'];current=d['current']
 if isinstance(current,dict):return {k:s[v] for k,v in current.items()}
 return {(s[i]['id'] if 'id' in s[i] else json.loads(s[i]['archive'])['id']):s[i] for i in current}
def replay(cp,prefix,expected):
 original=cp.read_bytes()
 a,b=out/(prefix+'-undo.json'),out/(prefix+'-redo.json')
 def cmd(kind,revision):
  c=out/(prefix+'-'+kind+'.commands.json')
  c.write_text(json.dumps(dict(schema='tomo.cli.kernel-batch/1',expected_revision=revision,commands=[dict(type=kind)])))
  return c
 assert run('apply','--commands',cmd('undo',1),'--checkpoint-in',cp,'--checkpoint-out',a)['revision']==2
 assert len(records(a))==0
 assert run('apply','--commands',cmd('redo',2),'--checkpoint-in',a,'--checkpoint-out',b)['revision']==3
 assert records(b)==expected and cp.read_bytes()==original
def mul(a,b):return [[sum(F(x)*F(y) for x,y in zip(row,col)) for col in zip(*b)] for row in a]
def si(m,f):
 n=[list(row) for row in m]
 for i in range(3):n[i][3]*=f
 return n
def refuse_out(args,target):
 assert not target.exists()
 err=run(*args,'--checkpoint-out',target,ok=False)
 assert not target.exists()
 return err
receipts={}
for src in m5['dxf']:
 p=source5/src['file'];assert sha(p)==src['sha256']
 q=out/(p.stem+'.json')
 if src['dirty']:
  refuse_out(('dxf-import-exact',p),q)
  continue
 reply=run('dxf-import-exact',p,'--checkpoint-out',q)
 assert reply['geometry_only'] and reply['revision']==1 and len(reply['entity_ids'])==6
 rec=records(q);assert len(rec)==6
 # Stable source-record and segment IDs; cold second import has exact bytes.
 ids={x['entity'] for x in reply['entity_ids']};assert ids==set(rec)
 second=out/(p.stem+'-repeat.json');run('dxf-import-exact',p,'--checkpoint-out',second)
 assert second.read_bytes()==q.read_bytes()
 frozen=q.read_bytes();run('dxf-import-exact',p,'--checkpoint-out',q,ok=False);assert q.read_bytes()==frozen
 replay(q,p.stem,rec)
 receipts[p.name]={'checkpoint_sha256':sha(q),'entities':len(rec)}
for src in m6['dxf']:
 p=source6/src['file'];assert sha(p)==src['sha256']
 reply=run('dxf-inspect-exact',p);assert reply['inspection_only']
 report=reply['report'];assert report['complete']==(not src['dirty']) and len(report['curves'])==8
 assert report['source_insunits']==src['units']
 assert sorted(r['kind'] for r in report['source_records'] if r['disposition']=='omitted')==(['POINT','SPLINE','TEXT'] if src['dirty'] else [])
 ellipse,=[x for x in report['curves'] if x['curve']['kind']=='ellipse']
 assert ellipse['curve']['radius_x']==4 and ellipse['curve']['radius_y']==2 and ellipse['domain']['max']==math.pi/2
 # A true inspectable partial ellipse is not yet a durable session entity.
 refuse_out(('dxf-import-exact',p),out/('inspect-only-'+p.stem+'.json'))
 receipts['inspect:'+p.name]={'curves':8,'complete':report['complete']}
for src in m6['rhino']:
 p=source6/src['file'];assert sha(p)==src['sha256']
 meta=run('3dm-metadata',p);assert meta['inspection_only']
 r=meta['report'];factor=.001 if src['unit']=='mm' else 1.
 assert r['units']['metres_per_unit']==factor
 assert len(r['text_dots'])==int(src['dirty'])
 if src['dirty']:
  dot,=r['text_dots'];assert xyz(dot['point_m'])==[1,2,3] and dot['primary']=='主注记' and dot['secondary']=='Second'
  # Metadata is admitted, but geometry with annotation is not made editable.
  refuse_out(('3dm-import',p),out/('dirty-'+p.stem+'.json'))
 else:
  nested=next(x for x in src['occurrences'] if not x['model'])
  for root in (x for x in src['occurrences'] if x['model']):
   reply=run('3dm-occurrences',p,'--root',root['id'],'--expect-revision',1)
   assert reply['inspection_only'] and reply['revision']==1 and reply['source_omissions']
   leaf,=reply['leaves'];expect=si(root['matrix'],factor)
   if root['definition']!=nested['definition']:expect=mul(expect,si(nested['matrix'],factor))
   assert leaf['geometry_to_world']==expect and leaf['definition_to_world']==expect
   assert leaf['root_instance_id']==root['id'] and leaf['material']==src['material']['id']
   run('3dm-occurrences',p,'--root',root['id'],'--expect-revision',2,ok=False)
  run('3dm-occurrences',p,'--root',nested['id'],'--expect-revision',1,ok=False)
  # Ordinary strict import cannot discard the original archive's opaque tables.
  refuse_out(('3dm-import',p),out/('opaque-'+p.stem+'.json'))
 receipts[p.name]={'metadata':True,'text_dots':len(r['text_dots'])}
for v in ('proper','reflection','double-reflection'):
 p=portable/'skp-source'/('authored-'+v+'.skp')
 inspect=run('skp-inspect-exact',p)
 assert inspect['inspection_only'] and inspect['recognized_inventory_only'] and inspect['recognized_complete']
 assert len(inspect['definitions'])==2
 q=out/(p.stem+'.json')
 if v!='proper':
  refuse_out(('skp-import',p),q)
 args=['skp-import',p,'--checkpoint-out',q,'--namespace','j2-cli']
 if v!='proper':args+=['--allow-cardinal-reflection']
 result=run(*args)
 assert result['revision']==1 and result['body_count']==2 and len(result['sources'])==2 and result['geometry_only']
 rec=records(q);assert len(rec)==2
 for src in result['sources']:
  assert len(src['vertices'])==6 and len(src['edges'])==9 and len(src['faces'])==5
 replay(q,p.stem,rec)
 receipts[p.name]={'checkpoint_sha256':sha(q),'bodies':2}
print(json.dumps({'gate':True,'cold_processes':count,'cli_sha256':sha(cli),'receipts':receipts},sort_keys=True))
