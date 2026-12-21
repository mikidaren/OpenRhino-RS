#!/usr/bin/env python3
"""Small fresh controller for each actual timed executable.

The large parent report/fixture parser must not inflate measured child RSS
through inherited pre-exec memory. Measure only the actual binary via wait4.
Controller startup and capture publication are outside the timed interval.
"""
import json,sys
from pathlib import Path
from run_e3 import run_process
binary,argv,work,out=Path(sys.argv[1]),json.loads(sys.argv[2]),Path(sys.argv[3]),Path(sys.argv[4])
stdout,stderr,metrics=run_process(binary,argv,b'',work,120)
(out/'child.stdout').write_bytes(stdout)
(out/'child.stderr').write_bytes(stderr)
(out/'child.metrics.json').write_text(json.dumps(metrics))
