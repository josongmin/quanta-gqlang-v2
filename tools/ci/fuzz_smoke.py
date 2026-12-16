#!/usr/bin/env python3
"""Bounded, local-only surface fuzz run with retained corpus and quiet logs."""

from __future__ import annotations

import argparse
import fcntl
import os
import shutil
import subprocess
import sys
from collections import deque
from contextlib import contextmanager
from pathlib import Path
from typing import Iterator

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.process_guard import ProcessTimeoutError, run_bounded  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
STATE = ROOT / "target/fuzz-smoke"
NIGHTLY = "nightly-2026-09-23"
CARGO_FUZZ = "cargo-fuzz 0.13.1"
TARGET = "surface_document"
BUILD_TIMEOUT_S = 600


class FuzzSmokeBusy(OSError):
    pass


@contextmanager
def lock_directory(directory: Path) -> Iterator[int]:
    directory.mkdir(parents=True, exist_ok=True)
    lock_path = directory / ".qglang-fuzz-smoke.lock"
    descriptor = os.open(lock_path, os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    with os.fdopen(descriptor, "w") as lock:
        try:
            fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise FuzzSmokeBusy(f"another run owns {directory}") from error
        yield lock.fileno()


def run_phase(
    phase: str, command: list[str], log: Path, env: dict[str, str], timeout_s: int,
    locks: tuple[int, ...],
) -> int:
    try:
        with log.open("wb") as output:
            status = run_bounded(
                command, cwd=ROOT, env=env, output_file=output, timeout_s=timeout_s,
                pass_fds=locks,
            ).returncode
    except ProcessTimeoutError as error:
        print(f"fuzz smoke: {phase}: {error}; log: {log}", file=sys.stderr)
        return 2
    if status:
        print(f"fuzz smoke: {phase} exited {status}; log: {log}", file=sys.stderr)
        with log.open(encoding="utf-8", errors="replace") as output:
            sys.stderr.writelines(deque(output, maxlen=20))
    return status


def run_smoke(seconds: int) -> int:
    env = os.environ.copy()
    env["CARGO_NET_OFFLINE"] = "true"
    if STATE.is_symlink():
        raise OSError("fuzz smoke state directory is redirected")
    target_dir = (ROOT / (env.get("CARGO_TARGET_DIR") or STATE / "build")).resolve()
    try:
        with lock_directory(STATE) as state_lock:
            if target_dir == STATE.resolve():
                return run_locked(seconds, env, target_dir, (state_lock,))
            with lock_directory(target_dir) as target_lock:
                return run_locked(seconds, env, target_dir, (state_lock, target_lock))
    except FuzzSmokeBusy as error:
        print(f"fuzz smoke: {error}", file=sys.stderr)
        return 2


def run_locked(seconds: int, env: dict[str, str], target_dir: Path, locks: tuple[int, ...]) -> int:
    cargo_fuzz = ["cargo", f"+{NIGHTLY}", "fuzz"]
    observed = run_bounded(
        [*cargo_fuzz, "--version"], cwd=ROOT,
        env=env, capture_output=True, text=True, timeout_s=30,
    )
    if observed.returncode or observed.stdout.strip() != CARGO_FUZZ:
        print(f"fuzz smoke: expected {CARGO_FUZZ} on {NIGHTLY}; got {observed.stdout.strip()!r}",
              file=sys.stderr)
        return 2

    corpus = STATE / "corpus" / TARGET
    artifacts = STATE / "artifacts" / TARGET
    corpus.mkdir(parents=True, exist_ok=True)
    artifacts.mkdir(parents=True, exist_ok=True)
    tracked = run_bounded(
        ["git", "ls-files", "-z", "--", f"fuzz/corpus/{TARGET}"], cwd=ROOT,
        capture_output=True, timeout_s=30,
    )
    tracked.check_returncode()
    seeds = [os.fsdecode(item) for item in tracked.stdout.split(b"\0") if item]
    if not seeds:
        print("fuzz smoke: no tracked seed corpus", file=sys.stderr)
        return 2
    for relative in seeds:
        source = ROOT / relative
        if not source.is_file() or source.is_symlink():
            print(f"fuzz smoke: invalid seed {relative}", file=sys.stderr)
            return 2
        target = corpus / source.name
        shutil.copyfile(source, target)

    host = run_bounded(
        ["rustc", f"+{NIGHTLY}", "--print", "host-tuple"], cwd=ROOT,
        env=env, capture_output=True, text=True, timeout_s=30,
    )
    host.check_returncode()
    triple = host.stdout.strip()
    if not triple or any(char not in "abcdefghijklmnopqrstuvwxyz0123456789_-" for char in triple):
        print(f"fuzz smoke: invalid nightly host tuple {triple!r}", file=sys.stderr)
        return 2
    build_log = STATE / "build.log"
    # Let the worker retain both locks if the driver is terminated while it
    # is still writing logs, corpus files, or the compiled executable.
    code = run_phase(
        "build",
        [*cargo_fuzz, "build", TARGET, "--target", triple, "--target-dir", str(target_dir)],
        build_log, env, BUILD_TIMEOUT_S, locks,
    )
    if code:
        return code
    executable = target_dir / triple / "release" / TARGET
    if executable.is_symlink() or not executable.is_file() or not os.access(executable, os.X_OK):
        print(f"fuzz smoke: build did not produce an executable at {executable}; log: {build_log}",
              file=sys.stderr)
        return 2

    # Preserve the pinned cargo-fuzz address-sanitizer option when running its
    # instrumented binary directly. Only the campaign consumes the run budget.
    asan = env.get("ASAN_OPTIONS")
    env["ASAN_OPTIONS"] = f"{asan}:detect_odr_violation=0" if asan else "detect_odr_violation=0"
    log = STATE / "last.log"
    code = run_phase(
        "campaign",
        [str(executable), str(corpus), f"-max_total_time={seconds}", "-timeout=5",
         "-verbosity=0", f"-artifact_prefix={artifacts}/"],
        log, env, seconds + 120, locks,
    )
    print(f"fuzz smoke: exit {code}; corpus files: {len(list(corpus.iterdir()))}; "
          f"log: {log}; artifacts: {artifacts}")
    return code


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--seconds", type=int, default=60)
    args = parser.parse_args()
    if not 1 <= args.seconds <= 300:
        parser.error("seconds must be between 1 and 300")
    try:
        return run_smoke(args.seconds)
    except (OSError, ProcessTimeoutError, subprocess.CalledProcessError) as error:
        print(f"fuzz smoke: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
