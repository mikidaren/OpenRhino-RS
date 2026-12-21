"""Run actual cold CLI export/import/re-export and verify atomic refusals."""
import sys,subprocess,json,hashlib
from pathlib import Path
cli=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve()
source=out/'i3-mixed-source.json';mapping=out/'i3-mixed-mapping.json'
mapping.write_bytes((Path(__file__).parent/"fixtures/i3/mixed-mapping.json").read_bytes())
def run(*args,good=True):
 p=subprocess.run([str(cli),*map(str,args)],capture_output=True,text=True)
 assert (p.returncode==0)==good,(args,p.returncode,p.stdout,p.stderr)
 return {'args':list(map(str,args)),'code':p.returncode,'stdout':p.stdout,'stderr':p.stderr}
a=out/'i3-mixed-cli.ifc';b=out/'i3-mixed-import.json';c=out/'i3-mixed-reexport.ifc';d=out/'i3-mixed-reimport.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
old=(sha(source),sha(mapping))
receipts=[run('ifc','export-model',source,'--mapping',mapping,'--out',a),run('ifc','import',a,'--out',b),run('ifc','re-export',b,'--out',c),run('ifc','import',c,'--out',d)]
assert a.read_bytes()==(out/'i3-mixed.ifc').read_bytes()
raw=json.loads(mapping.read_text())
badmap=out/'i3-bad-mapping.json';refused=out/'i3-refused.ifc'
for label,change in [('revision',lambda v:v.update(expected_revision=999)),('missing_occurrence',lambda v:v['mapping']['occurrences'].pop()),('unknown_profile',lambda v:v['profiles'][0].update(body_id='absent')),('missing_opening',lambda v:v['openings'].clear())]:
 v=json.loads(mapping.read_text());change(v);badmap.write_text(json.dumps(v))
 receipts.append(run('ifc','export-model',source,'--mapping',badmap,'--out',refused,good=False))
 assert not refused.exists(),label
old_a=sha(a)
receipts.append(run('ifc','export-model',source,'--mapping',mapping,'--out',a,good=False))
assert old_a==sha(a) and old==(sha(source),sha(mapping))
(out/'i3-portable-input.json').write_text(json.dumps({'checkpoint':source.read_text(),'mapping':raw},ensure_ascii=False))
(out/'i3-cli-receipts.json').write_text(json.dumps({'processes':len(receipts),'first_sha':sha(a),'second_sha':sha(c),'receipts':receipts},indent=2))
