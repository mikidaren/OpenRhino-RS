#!/usr/bin/env python3
"""Run the same native persistence test binary in fresh phase-isolated children."""

import argparse
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

MARKER = "TOMO_PERSISTENCE "


def parse_binary(raw):
    label, sep, path = raw.partition("=")
    if not sep or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", label):
        raise argparse.ArgumentTypeError("expected label=/absolute/path/to/test-binary")
    binary = Path(path).resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise argparse.ArgumentTypeError(f"not an executable test binary: {binary}")
    return label, binary


def run_phase(binary, case, phase, fixture, log, timeout):
    env = dict(
        os.environ,
        TOMO_HISTORY_BENCH_CASE=case,
        TOMO_HISTORY_BENCH_PHASE=phase,
        TOMO_HISTORY_BENCH_DIR=str(fixture),
        RUST_TEST_THREADS="1",
    )
    started = time.monotonic()
    # wait4 returns per-process RSS rather than the maximum over all previous
    # children. Redirect to a file so a quiet/slow child cannot fill a pipe.
    with log.open("w", encoding="utf-8") as output:
        worker = subprocess.Popen(
            [str(binary), "native_checkpoint_persistence", "--exact", "--nocapture"],
            stdout=output,
            stderr=subprocess.STDOUT,
            env=env,
        )
        timed_out = False
        while True:
            pid, status, usage = os.wait4(worker.pid, os.WNOHANG)
            if pid:
                break
            if time.monotonic() - started > timeout:
                worker.kill()
                pid, status, usage = os.wait4(worker.pid, 0)
                timed_out = True
                break
            time.sleep(0.05)
        worker.returncode = os.waitstatus_to_exitcode(status)
    elapsed = (time.monotonic() - started) * 1000
    # Linux ru_maxrss is in KiB. On macOS it is bytes; report one unit.
    rss_kib = usage.ru_maxrss // 1024 if sys.platform == "darwin" else usage.ru_maxrss
    meta = {
        "child_elapsed_ms": elapsed,
        "child_peak_rss_kib": rss_kib,
        "process_exit_code": worker.returncode,
        "timed_out": timed_out,
        "log": str(log),
    }
    if worker.returncode != 0 or timed_out:
        return {"phase": phase, **meta}
    receipts = [
        json.loads(line.split(MARKER, 1)[1])
        for line in log.read_text(encoding="utf-8").splitlines()
        if MARKER in line
    ]
    if len(receipts) != 1 or receipts[0]["phase"] != phase:
        raise RuntimeError(f"missing/ambiguous native {phase} receipt: {log}")
    return {**receipts[0], **meta}


def write_report(output, report):
    tmp = output / "results.tmp.json"
    tmp.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    tmp.replace(output / "results.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary", action="append", type=parse_binary, required=True,
        help="repeat label=TEST_BINARY; first is baseline when comparing"
    )
    parser.add_argument("--case", action="append", choices=["smoke", "5k", "10k"])
    parser.add_argument("--output", type=Path, required=True, help="new output directory")
    parser.add_argument("--timeout", type=float, default=1800, help="seconds per child")
    parser.add_argument(
        "--verify-legacy-open", action="store_true",
        help="also use each newer binary to cold-replay the first binary's archive"
    )
    args = parser.parse_args()
    cases = args.case or ["5k", "10k"]
    binaries = dict(args.binary)
    if len(binaries) != len(args.binary):
        parser.error("binary labels must be unique")
    if args.verify_legacy_open and len(binaries) < 2:
        parser.error("legacy open comparison needs at least two binaries")
    if not hasattr(os, "wait4"):
        parser.error("this process-isolated RSS runner needs Unix wait4 (Linux/macOS)")
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    report = {"format": "tomo-native-checkpoint-history-results/1", "results": {}, "comparison": {}}

    def measured(binary, case, phase, fixture, log):
        result = run_phase(binary, case, phase, fixture, log, args.timeout)
        if result["process_exit_code"] != 0 or result["timed_out"]:
            report["failure"] = result
            write_report(output, report)
            raise RuntimeError(f"native {case} {phase} failed; see {log}")
        return result

    for case in cases:
        rows = {}
        report["results"][case] = rows
        manifest = None
        baseline_fixture = None
        for label, binary in binaries.items():
            folder = output / case / label
            folder.mkdir(parents=True)
            fixture = folder / "fixture"
            save = measured(binary, case, "save", fixture, folder / "save.log")
            rows[label] = {"save": save}
            write_report(output, report)
            print(
                f"{case} {label} save: {save['schema']} {save['archive_bytes']} B; "
                f"{save['save_ms']:.1f} ms; peak {save['child_peak_rss_kib']} KiB",
                flush=True,
            )
            cold = measured(binary, case, "cold", fixture, folder / "cold.log")
            rows[label]["cold"] = cold
            write_report(output, report)
            if cold["archive_sha256"] != save["archive_sha256"]:
                raise RuntimeError(f"{case} {label}: cold-opened bytes do not match saved archive")
            if cold["saved_state_sha256"] != save["saved_state_sha256"]:
                raise RuntimeError(f"{case} {label}: cold-opened state differs from source")
            print(
                f"{case} {label} cold: {cold['cold_reopen_ms']:.1f} ms; peak "
                f"{cold['child_peak_rss_kib']} KiB; Undo/Redo first "
                f"{cold['undo']['first_ms']:.2f}/{cold['redo']['first_ms']:.2f} ms; "
                f"{cold['verified_state_checks']} complete state checks",
                flush=True,
            )
            its_manifest = json.loads((fixture / "timeline.json").read_text(encoding="utf-8"))
            keys = ("format", "workload", "states", "cursor", "revision")
            if manifest is None:
                manifest = {key: its_manifest[key] for key in keys}
                baseline_fixture = fixture
                continue
            if any(its_manifest[key] != manifest[key] for key in keys):
                raise RuntimeError(f"{case} {label}: live model history differs from baseline")
            if args.verify_legacy_open:
                legacy = measured(binary, case, "cold", baseline_fixture, folder / "legacy-cold.log")
                rows[label]["legacy_cold"] = legacy
                write_report(output, report)
        report["comparison"][case] = {
            "all_live_state_digests_match_baseline": len(binaries) > 1,
            "unique_history_states": len(manifest["states"]),
        }
        write_report(output, report)


if __name__ == "__main__":
    main()
