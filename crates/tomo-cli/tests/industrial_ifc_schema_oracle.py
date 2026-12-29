#!/usr/bin/env python3
"""Independent IfcOpenShell schema+EXPRESS gate; intentionally does not duplicate geometry oracle."""
import argparse, hashlib, json, resource, time
from pathlib import Path
import ifcopenshell
import ifcopenshell.validate as validate
p=argparse.ArgumentParser();p.add_argument("source",type=Path); p.add_argument("--count",type=int,default=10000); p.add_argument("--min-bytes",type=int,default=25000000);a=p.parse_args()
t=time.perf_counter()
with a.source.open("rb") as reader:
    sha=hashlib.file_digest(reader,"sha256").hexdigest()
size=a.source.stat().st_size; assert size>=a.min_bytes
logger=validate.json_logger()
validate.validate(str(a.source),logger,express_rules=True)
model=ifcopenshell.open(str(a.source),readonly=True); assert model.schema=="IFC4"
products=[x for x in model.by_type("IfcElement") if not x.is_a("IfcFeatureElement")]
assert len(products)==a.count
roots=model.by_type("IfcRoot")
assert len({x.GlobalId for x in roots})==len(roots)
result={"oracle":ifcopenshell.version,"sha256":sha,"bytes":size,"products":len(products),
        "schema":model.schema,"expressDiagnostics":len(logger.statements),"examples":logger.statements[:8],
        "seconds":time.perf_counter()-t,"peakRssKiB":resource.getrusage(resource.RUSAGE_SELF).ru_maxrss}
print(json.dumps(result,indent=2,default=str))
raise SystemExit(bool(logger.statements))
