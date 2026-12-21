"""Bind exact author bytes, deterministic synthetic SKP and pinned upstream fixtures."""
import json,hashlib,sys
from pathlib import Path
sources,skp,upstream,out=map(Path,sys.argv[1:5])
manifest=json.loads((sources/'source-manifest.json').read_text())
rows=[]
def add(p,kind,sha=None):
 raw=p.read_bytes();actual=hashlib.sha256(raw).hexdigest()
 if sha is not None:assert actual==sha,(p,actual,sha)
 rows.append(dict(name=p.name,kind=kind,bytes=list(raw)))
for k,kind in [('rhino','3dm'),('dxf','dxf')]:
 for x in manifest[k]:add(sources/x['file'],kind,x['sha256'])
for p in sorted(skp.glob('*.skp')):add(p,'skp')
for name,digest in [
 ('nesting_2021.skp','7603d7e73503fcb18b4975f5bfd63933c08da487913c5fe1afae78d417374384'),
 ('instanced_hidden_vff.skp','f29058fb296ed85926ec08c1244693b9a24bea0f7a1cd57473c3b04b260a22cb')
]:add(upstream/name,'skp',digest)
# Benign truncated archive and invalid encoding negatives, not crafted exploit data.
for kind,ext in [('3dm','.3dm'),('dxf','.dxf'),('skp','.skp')]:
 src=next(x for x in rows if x['kind']==kind)
 rows.append(dict(name='truncated'+ext,kind=kind,bytes=src['bytes'][:17]))
out.write_text(json.dumps(rows,separators=(',',':')))
print(json.dumps({x['name']:hashlib.sha256(bytes(x['bytes'])).hexdigest() for x in rows},sort_keys=True))
