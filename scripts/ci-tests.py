#!/usr/bin/env python3
"""Run every module target, or a deterministic slice of its CLI tests on stable Rust."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import time

PACKAGE = "dutchman-electronics"


def cli_tests(listing):
    return sorted(line.removesuffix(": test") for line in listing.splitlines()
                  if line.endswith(": test"))


def partition(names, index, count):
    if count < 1 or not 0 <= index < count:
        raise ValueError("shard index must be in [0, count)")
    return sorted(names)[index::count]


def module_commands(metadata):
    package = next(p for p in metadata["packages"] if p["name"] == PACKAGE)
    commands = [["cargo", "test", "--locked", "-p", PACKAGE, "--lib", "--bins", "--examples"]]
    for target in package["targets"]:
        if "test" in target["kind"] and target["name"] != "cli":
            commands.append(["cargo", "test", "--locked", "-p", PACKAGE, "--test", target["name"]])
    commands.append(["cargo", "test", "--locked", "-p", PACKAGE, "--doc"])
    return commands


def run_cli(index, count, workers, output="."):
    build = subprocess.run(
        ["cargo", "test", "--locked", "-p", PACKAGE, "--test", "cli", "--no-run", "--message-format=json"],
        check=True, text=True, stdout=subprocess.PIPE)
    artifacts = [json.loads(line) for line in build.stdout.splitlines()]
    binaries = {a["executable"] for a in artifacts
                if a.get("reason") == "compiler-artifact" and a.get("executable")
                and a.get("profile", {}).get("test") and a["target"]["name"] == "cli"}
    if len(binaries) != 1:
        raise RuntimeError(f"expected one CLI test executable, got {binaries}")
    binary = binaries.pop()
    listing = subprocess.check_output([binary, "--list", "--format", "terse"], text=True)
    names = cli_tests(listing)
    if not names:
        raise RuntimeError("CLI test discovery returned no tests")
    selected = partition(names, index, count)
    print(f"CLI shard {index + 1}/{count}: {len(selected)}/{len(names)} tests", flush=True)

    def run(name):
        start = time.monotonic()
        result = subprocess.run([binary, "--exact", name, "--nocapture"],
                                text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        elapsed = time.monotonic() - start
        # Keep ignored tests ignored, just as cargo test does by default.
        print(f"{result.stdout}\nTIMING {elapsed:.3f}s {name}", flush=True)
        return {"test": name, "seconds": elapsed, "exit_code": result.returncode}

    start = time.monotonic()
    with ThreadPoolExecutor(max_workers=workers) as pool:
        results = list(pool.map(run, selected))
    elapsed = time.monotonic() - start
    report = {"shard": index, "count": count, "wall_seconds": elapsed, "tests": results}
    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    (output / f"cli-timings-{index}.json").write_text(json.dumps(report, indent=2) + "\n")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as out:
            out.write(f"CLI shard {index + 1}/{count}: {elapsed:.1f} s\n\n| Test | Seconds |\n|---|---:|\n")
            for result in sorted(results, key=lambda r: -r["seconds"]):
                out.write(f"| {result['test']} | {result['seconds']:.3f} |\n")
    return int(any(r["exit_code"] for r in results))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["module", "cli"])
    parser.add_argument("--index", type=int, default=0)
    parser.add_argument("--count", type=int, default=1)
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--output", default=".")
    args = parser.parse_args()
    partition([], args.index, args.count)
    if args.workers < 1:
        parser.error("workers must be positive")
    if args.mode == "cli":
        return run_cli(args.index, args.count, args.workers, args.output)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version=1"], text=True))
    for command in module_commands(metadata):
        subprocess.run(command, check=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
