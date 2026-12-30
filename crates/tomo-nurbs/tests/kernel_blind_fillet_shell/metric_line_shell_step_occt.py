"""Independently validate 50 real public metric line-shell STEP artifacts."""
from collections import Counter
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import sys

src = Path(__file__).with_name("slanted_step_occt.py")
spec = importlib.util.spec_from_file_location("public_step_occt", src)
oracle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(oracle)
SCHEMAS = ("Ap214", "Ap242")
COUNTS = {"affine_shell_batch": 1, "oblique_l_shell": 12, "oblique_l_offset": 12}


def main():
    rows = json.loads(Path(sys.argv[1]).read_text())
    wanted = {(f, i, schema) for f, n in COUNTS.items() for i in range(n) for schema in SCHEMAS}
    seen, paths, counts, proof = set(), set(), Counter(), []
    maxima = {"native": [0.0] * 3, "recipe": [0.0] * 3}
    for row in rows:
        for run in row["schema"]:
            sig = row["family"], row["index"], run["schema"]
            out = {"family":sig[0], "index":sig[1], "schema":sig[2], "native_status":run["status"]}
            try:
                assert sig in wanted and sig not in seen, "unexpected or duplicate frozen seed"
                seen.add(sig)
                assert run["status"] == "exact", run.get("error", run["status"])
                path = Path(run["step_path"]).resolve()
                assert path not in paths, "duplicate exchange artifact"
                paths.add(path)
                data = path.read_bytes()
                assert b"MANIFOLD_SOLID_BREP(" in data and b"CLOSED_SHELL(" in data
                assert b"FACETED_BREP" not in data and b"TRIANGULATED_FACE_SET" not in data
                assert data.count(b"=FACE_BOUND(") == (sig[0] == "oblique_l_shell")
                p, counts_, chi = oracle.physical(path)
                assert chi == row["euler"], (chi,row["euler"])
                assert counts_[2] == row["faces"], (counts_,row["faces"])
                for name, key in [("native","native"), ("recipe","expected")]:
                    err = oracle.agree(p,row[key])
                    maxima[name] = [max(x,y) for x,y in zip(maxima[name],err)]
                    out[f"{name}_delta_si"] = err
                out.update(status="occt_exact", topology=counts_, euler=chi,
                           volume=p[0], area=p[1], world_centroid=p[2],
                           path=str(path), sha256=sha256(data).hexdigest())
                counts[sig[0]] += 1
            except Exception as exc:
                out.update(status="failed", error=str(exc))
            proof.append(out)
    good = len(rows) == 25 and seen == wanted and len(proof) == 50 and all(counts[f] == 2*n for f,n in COUNTS.items())
    print(json.dumps({"occt":oracle.OCP.__version__, "actual_pass":sum(counts.values()),
                      "expected":50, "by_family":dict(counts), "max_delta_si_v_a_c":maxima,
                      "all_exact":good, "records":proof}, indent=2))
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main())
