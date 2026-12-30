"""Compare actual frozen D/E native receipts, not regenerated shapes.
Usage:
  python metric_shell_step_legacy_bytes.py <D annular JSON> <D sealed JSONL> <E annular JSON> <E sealed JSONL>
All 48 old stock/open and 12 old sealed files must survive byte-for-byte.
"""
import json
from hashlib import sha256
from pathlib import Path
import sys


def receipts(annular, sealed, expected_sealed):
    ans = {}
    for r in json.loads(Path(annular).read_text()):
        key = ("annular", r["stage"], r["index"], r["schema"])
        assert key not in ans and r["written"] and not r["error"] and r["byte_exact"] and r["step_reexport_bytes_equal"], r
        ans[key] = Path(r["file"])
    assert len(ans) == 48
    for line in Path(sealed).read_text().splitlines():
        r = json.loads(line)
        for step in r["steps"]:
            result = step["result"]
            key = ("sealed", r["index"], step["schema"])
            if not result.get("file"):
                assert expected_sealed == 12 and r["index"] % 2 == 0 and "represented losslessly" in result["write_error"]
                continue
            assert key not in ans and result["exact_archive"] and result["native_json_bytes_equal"] and result["step_reexport_bytes_equal"]
            ans[key] = Path(result["file"])
    assert len(ans) == 48 + expected_sealed
    return ans


def main():
    old_a, old_s, new_a, new_s = sys.argv[1:]
    prior = receipts(old_a, old_s, 12)
    after = receipts(new_a, new_s, 24)
    assert prior.keys() <= after.keys()
    added = after.keys() - prior.keys()
    assert added == {("sealed",i,sc) for i in range(0,12,2) for sc in ("AP214","AP242")}
    for key,p in sorted(prior.items()):
        old = p.read_bytes()
        assert old == after[key].read_bytes(), f"legacy STEP changed: {key}"
        print(sha256(old).hexdigest(), *key)
    print("48 stock/open + 12 Boolean sealed files byte-identical. 12 new authored sealed files.")


if __name__ == "__main__":
    main()
