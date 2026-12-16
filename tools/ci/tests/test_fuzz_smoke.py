from __future__ import annotations

import fcntl
import os
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
from subprocess import CompletedProcess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from tools.ci import fuzz_smoke
from tools.process_guard import ProcessTimeoutError


class FuzzSmokeTest(unittest.TestCase):
    HOST = "aarch64-apple-darwin"

    def setUp(self) -> None:
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.state = self.root / "target/fuzz-smoke"
        self.target_dir = self.root / "custom-target"
        self.executable = self.target_dir / self.HOST / "release/surface_document"
        self.seed = Path("fuzz/corpus/surface_document/mixed")
        (self.root / self.seed).parent.mkdir(parents=True)
        (self.root / self.seed).write_bytes(b"let answer = 42")
        self.calls = []
        self.build_error = None
        self.produce_executable = True

    def fake_run(self, command, **kwargs):
        self.calls.append((command, kwargs.get("env"), kwargs["timeout_s"]))
        if command[0] == "git":
            return CompletedProcess(command, 0, bytes(self.seed) + b"\0")
        if command[-1] == "--version":
            return CompletedProcess(command, 0, fuzz_smoke.CARGO_FUZZ + "\n")
        if command[-1] == "host-tuple":
            return CompletedProcess(command, 0, self.HOST + "\n")
        locks = tuple(os.fstat(fd) for fd in kwargs["pass_fds"])
        self.assertEqual(len(locks), 2)
        for metadata, directory in zip(locks, (self.state, self.target_dir)):
            self.assertTrue(os.path.samestat(metadata, (directory / ".qglang-fuzz-smoke.lock").stat()))
        if command[3] == "build":
            kwargs["output_file"].write(b"build output\n")
            if self.build_error == "timeout":
                raise ProcessTimeoutError(command, kwargs["timeout_s"])
            if self.build_error == "failure":
                return CompletedProcess(command, 1)
            if self.produce_executable:
                self.executable.parent.mkdir(parents=True, exist_ok=True)
                self.executable.write_bytes(b"fixture")
                self.executable.chmod(0o700)
            return CompletedProcess(command, 0)
        self.assertEqual(Path(command[0]), self.executable)
        kwargs["output_file"].write(b"campaign output\n")
        return CompletedProcess(command, 0)

    def run_smoke(self):
        output, errors = StringIO(), StringIO()
        with (
            patch.object(fuzz_smoke, "ROOT", self.root),
            patch.object(fuzz_smoke, "STATE", self.state),
            patch.object(fuzz_smoke, "run_bounded", self.fake_run),
            patch.dict("os.environ", {"CARGO_TARGET_DIR": "custom-target", "ASAN_OPTIONS": "detect_leaks=0"}),
            redirect_stdout(output),
            redirect_stderr(errors),
        ):
            return fuzz_smoke.run_smoke(1), errors

    def test_build_and_executable_use_separate_deadlines_and_logs(self) -> None:
        code, errors = self.run_smoke()
        self.assertEqual((code, errors.getvalue()), (0, ""))
        (build, build_env, build_timeout), (run, run_env, run_timeout) = self.calls[-2:]
        self.assertEqual(build[3:], [
            "build", "surface_document", "--target", self.HOST, "--target-dir", str(self.target_dir),
        ])
        self.assertEqual(build_env["CARGO_NET_OFFLINE"], "true")
        self.assertEqual(build_timeout, 600)
        self.assertEqual(run[:2], [str(self.executable), str(self.state / "corpus/surface_document")])
        self.assertIn("-max_total_time=1", run)
        self.assertIn("-timeout=5", run)
        self.assertEqual(run_env["ASAN_OPTIONS"], "detect_leaks=0:detect_odr_violation=0")
        self.assertEqual(run_timeout, 121)
        self.assertEqual((self.state / "build.log").read_bytes(), b"build output\n")
        self.assertEqual((self.state / "last.log").read_bytes(), b"campaign output\n")
        self.assertEqual((self.state / "corpus/surface_document/mixed").read_bytes(), b"let answer = 42")

    def test_build_failure_cannot_launch_an_existing_artifact(self) -> None:
        self.executable.parent.mkdir(parents=True)
        self.executable.touch(mode=0o700)
        for failure, expected in (("failure", 1), ("timeout", 2)):
            with self.subTest(failure=failure):
                self.build_error = failure
                code, errors = self.run_smoke()
                self.assertEqual(code, expected)
                self.assertEqual(self.calls[-1][0][3], "build")
                self.assertIn("build.log", errors.getvalue())
                self.assertFalse((self.state / "last.log").exists())

    def test_success_without_an_executable_fails_closed(self) -> None:
        self.produce_executable = False
        code, errors = self.run_smoke()
        self.assertEqual(code, 2)
        self.assertEqual(self.calls[-1][0][3], "build")
        self.assertIn("did not produce an executable", errors.getvalue())
        self.assertFalse((self.state / "last.log").exists())

    def test_busy_run_preserves_active_logs_and_refuses_before_any_command(self) -> None:
        self.state.mkdir(parents=True)
        self.target_dir.mkdir()
        log = self.state / "last.log"
        log.write_bytes(b"active campaign\n")
        for directory in (self.state, self.target_dir):
            with self.subTest(directory=directory):
                with (directory / ".qglang-fuzz-smoke.lock").open("w") as lock:
                    fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                    code, errors = self.run_smoke()
                self.assertEqual(code, 2)
                self.assertIn("another run owns", errors.getvalue())
                self.assertEqual(self.calls, [])
                self.assertEqual(log.read_bytes(), b"active campaign\n")
        self.assertEqual(self.run_smoke()[0], 0)
