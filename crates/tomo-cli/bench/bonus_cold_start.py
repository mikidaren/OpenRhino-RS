#!/usr/bin/env python3
"""Measure fresh tomo3d processes; does not build binaries or purge OS caches.

First use the Rust integration test to generate the synthetic fixture:
    mkdir -p /tmp/tomo-bonus-fixture
    TOMO_CLI_BONUS_BENCH_FIXTURES=/tmp/tomo-bonus-fixture \
      cargo test -p tomo-cli --test bonus_cold_start bonus_cold_started_cli
Then use already-built, comparable release binaries:
    python3 crates/tomo-cli/bench/bonus_cold_start.py \
      --baseline-bin /absolute/base/tomo3d --candidate-bin /absolute/new/tomo3d \
      --fixture-dir /tmp/tomo-bonus-fixture --repeats 30

Reports wall-clock spawn through process exit, including transport and I/O.
Process-cold != first boot or cold filesystem cache. The first observation is
separate from the distribution; no cache-clearing privileges are required.
"""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import time

PROTOCOL = "2025-06-18"
HELLO = (
    b'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":'
    b'"2025-06-18","capabilities":{},"clientInfo":{"name":"tomo-bonus-bench","version":"1"}}}\n'
    b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    b'{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}\n'
)
LEGACY_TOOLS = (
    "tomo3d_catalog",
    "tomo3d_eval",
    "tomo3d_cmd",
    "tomo3d_inspect",
    "tomo3d_convert",
    "tomo3d_render",
    "tomo3d_animate",
)
EXP = "tomo3d-bonus-cold-doorway/1"


def require(predicate, message):
    if not predicate:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def file_sha(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_legacy(data):
    initialized, listed = (json.loads(line) for line in data.splitlines())
    require(initialized["id"] == 1, "MCP initialize id changed")
    require(initialized["result"]["protocolVersion"] == PROTOCOL, "MCP protocol changed")
    require(listed["id"] == 2, "MCP tools/list id changed")
    names = tuple(tool["name"] for tool in listed["result"]["tools"])
    require(names == LEGACY_TOOLS, "changed ordinary MCP tool contract")


def child(binary, args, cwd, timeout, data=None):
    wall_start = time.perf_counter_ns()
    process = subprocess.run(
        [str(binary), *args],
        cwd=cwd,
        input=b"" if data is None else data,
        capture_output=True,
        timeout=timeout,
        check=False,
    )
    elapsed = time.perf_counter_ns() - wall_start
    require(process.returncode == 0, f"{tuple(args[:2])} failed: {process.stderr[-512:]!r}")
    return elapsed, process.stdout


def stats(samples):
    first, *rest = samples
    ordered = sorted(rest)

    def nearest_rank(quantile):
        return ordered[math.ceil(quantile * len(ordered)) - 1] / 1e6

    return {
        "first_observation_ms": first / 1e6,
        "repeated_n": len(rest),
        "p50_ms": nearest_rank(0.50),
        "p95_ms": nearest_rank(0.95),
        "max_ms": max(rest) / 1e6,
        "samples_ns": rest,
    }


def names_in_manifest(manifest):
    return (
        manifest["checkpoint_in"],
        manifest["redo_commands"],
        "replayed.checkpoint.json",
        manifest["golden_step"]["ap214"],
        manifest["golden_step"]["ap242"],
    )


def read_fixture(directory):
    manifestfile = directory / "manifest.json"
    manifest = json.loads(manifestfile.read_bytes())
    require(manifest["fixture"] == EXP, "expected generated synthetic fixture manifest")
    checkpoint, redo, replayed, ap214, ap242 = names_in_manifest(manifest)
    require(len({checkpoint, redo, replayed, ap214, ap242}) == 5, "fixture name alias")
    filehashes = {"manifest.json": file_sha(manifestfile)}
    for name in names_in_manifest(manifest):
        require(name not in {"", ".", ".."} and Path(name).name == name, "expected fixture basename")
        require(not (directory / name).is_symlink(), "fixture may not use symlink")
        filehashes[name] = file_sha(directory / name)
    require(manifest["expected"]["volume"] == 7.25, "expected established doorway oracle")
    for name in (ap214, ap242):
        with (directory / name).open("rb") as step:
            require(step.read(13) == b"ISO-10303-21;", "fixture reference is not ASCII STEP")
    return manifest, filehashes


def verify_kernel_step(binary, directory, manifest, hashes, cwd, timeout):
    checkpoint, redo, _, ap214, ap242 = names_in_manifest(manifest)
    output = "cold.replayed.json"
    ns, raw = child(
        binary,
        [
            "kernel", "apply", "--commands", str(directory / redo),
            "--checkpoint-in", str(directory / checkpoint), "--checkpoint-out", output,
        ],
        cwd, timeout,
    )
    rr = json.loads(raw)
    require(rr["ok"] and rr["command"] == "kernel apply" and rr["revision"] == 4,
            "cold CLI did not replay the expected revision")
    require((Path(cwd) / output).is_file(), "cold CLI did not write a checkpoint")
    elapsed = {"kernel_redo_from_checkpoint": ns}
    for schema, golden_name in (("ap214", ap214), ("ap242", ap242)):
        # Start separate processes per schema, each opens checkpoint independently.
        step_file = f"cold-{schema}.step"
        ns, raw = child(
            binary,
            [
                "kernel", "step", output, "--body-id", manifest["wall"]["id"],
                "--schema", schema, "--out", step_file,
            ],
            cwd, timeout,
        )
        file = Path(cwd) / step_file
        rr = json.loads(raw)
        require(rr["ok"] and rr["command"] == "kernel step" and rr["schema"] == schema
                and rr["body_id"] == manifest["wall"]["id"] and rr["bytes"] == file.stat().st_size,
                "wrong cold STEP receipt")
        require(file_sha(file) == hashes[golden_name], f"{schema} differs from certified reference")
        elapsed[f"kernel_cold_step_{schema}"] = ns
    return elapsed


def benchmark(args):
    binaries = {
        "baseline": args.baseline_bin.resolve(strict=True),
        "candidate": args.candidate_bin.resolve(strict=True),
    }
    require(binaries["baseline"] != binaries["candidate"], "supply separate compiled binaries")
    require(all(p.is_file() for p in binaries.values()), "binaries must be executable files")
    binary_hashes = {label: file_sha(path) for label, path in binaries.items()}
    require(binary_hashes["baseline"] != binary_hashes["candidate"],
            "baseline and candidate binaries are byte-identical; no comparison to report")
    references = {}
    if args.fixture_dir is not None:
        directory = args.fixture_dir.resolve(strict=True)
        manifest, references = read_fixture(directory)
    samples = {label: [] for label in binaries}
    steps = {}
    legacy_stdout = None
    for i in range(args.repeats + 1):
        order = ("baseline", "candidate") if i % 2 == 0 else ("candidate", "baseline")
        for label in order:
            with tempfile.TemporaryDirectory(prefix="tomo-start-") as cwd:
                duration, stdout = child(binaries[label], ["mcp"], cwd, args.timeout, HELLO)
            verify_legacy(stdout)
            if legacy_stdout is None:
                legacy_stdout = stdout
            require(stdout == legacy_stdout, "legacy MCP stdout differs across runs or binaries")
            samples[label].append(duration)
        if args.fixture_dir is not None:
            with tempfile.TemporaryDirectory(prefix="tomo-step-") as cwd:
                elapsed = verify_kernel_step(
                    binaries["candidate"], directory, manifest, references, cwd, args.timeout,
                )
            for workload, ms in elapsed.items():
                steps.setdefault(workload, []).append(ms)
    require(all(file_sha(binaries[k]) == v for k, v in binary_hashes.items()),
            "a benchmark binary changed during sampling")
    if args.fixture_dir is not None:
        require(read_fixture(directory)[1] == references, "fixture changed during benchmark")
    return {
        "experiment": "tomo3d-bonus-cli-cold/1",
        "timed_region": "process spawn through exit; excludes compile, fixture SHA and validation",
        "cache_state": "fresh process each invocation; OS page cache not controlled",
        "sample_order": "alternating AB/BA for legacy; candidate exact runs after each pair",
        "statistics": "nearest-rank percentile; first observation excluded",
        "platform": platform.platform(),
        "architecture": platform.machine(),
        "available_cpu_count": os.cpu_count(),
        "prebuilt_binary_sha256": binary_hashes,
        "legacy_identical_stdout_sha256": sha(legacy_stdout),
        "mcp_request_sha256": sha(HELLO),
        "synthetic_fixture_sha256": references,
        "legacy_mcp_start_list_exit": {k: stats(v) for k, v in samples.items()},
        "candidate_exact_only": {k: stats(v) for k, v in steps.items()},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline-bin", required=True, type=Path)
    parser.add_argument("--candidate-bin", required=True, type=Path)
    parser.add_argument("--fixture-dir", type=Path)
    parser.add_argument("--repeats", default=30, type=int)
    parser.add_argument("--timeout", default=20, type=float)
    args = parser.parse_args()
    if not 20 <= args.repeats <= 200:
        parser.error("--repeats must be 20–200")
    if not math.isfinite(args.timeout) or not 0 < args.timeout <= 120:
        parser.error("--timeout must be finite and in (0,120]")
    try:
        result = benchmark(args)
    except (KeyError, OSError, ValueError, subprocess.TimeoutExpired) as exc:
        parser.exit(1, f"benchmark receipt rejected: {exc}\n")
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
