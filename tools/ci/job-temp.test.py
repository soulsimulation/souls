import importlib.util
import contextlib
import io
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).with_name('job-temp.py')
spec = importlib.util.spec_from_file_location('job_temp', SCRIPT)
job_temp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(job_temp)


@unittest.skipUnless(sys.platform == 'linux', 'Linux process ownership and signals')
class JobTempTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='job-temp-fixture-')
        self.root = Path(self.tmp.name)
        # On shared hosts, unreadable same-user processes must retain all temp data.
        self.inspectable = job_temp.references() is not None

    def tearDown(self):
        self.tmp.cleanup()

    def command(self, *args, **kwargs):
        return subprocess.run([sys.executable, str(SCRIPT), '--root', str(self.root), *args],
                              text=True, capture_output=True, **kwargs)

    def stale(self, owner=99999999):
        path = job_temp.create(self.root, owner)
        record = json.loads((path / 'owner.json').read_text())
        record.update(pid=owner, identity=['old-boot', '0'])
        (path / 'owner.json').write_text(json.dumps(record))
        old = time.time() - 90000
        os.utime(path, (old, old))
        return path

    def test_success_and_failure_remove_all_job_files_and_preserve_exit(self):
        for code in (0, 37):
            r = self.command('run', '--', 'sh', '-c',
                             'test "$TMPDIR" = "$TMP" && test "$TEMP" = "$TMPDIR"; '
                             'mkdir "$TMPDIR/nested"; echo payload > "$TMPDIR/nested/file"; '
                             f'exit {code}')
            self.assertEqual(r.returncode, code, r.stderr)
            self.assertEqual(json.loads(r.stdout)['removed'], self.inspectable)
            self.assertEqual(len(list(self.root.glob('job-*'))), 0 if self.inspectable else (1 if code == 0 else 2))

    def test_signal_stops_child_before_cleanup(self):
        ready = self.root / 'ready'
        p = subprocess.Popen([sys.executable, str(SCRIPT), '--root', str(self.root), 'run', '--',
                              'sh', '-c', 'echo ready > "$1"; sleep 60', 'sh', str(ready)],
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            for _ in range(100):
                if ready.exists():
                    break
                time.sleep(0.02)
            self.assertTrue(ready.exists())
            p.send_signal(signal.SIGTERM)
            stdout, stderr = p.communicate(timeout=10)
            self.assertEqual(p.returncode, 143, stderr)
            self.assertEqual(json.loads(stdout)['removed'], self.inspectable)
            self.assertEqual(len(list(self.root.glob('job-*'))), 0 if self.inspectable else 1)
        finally:
            if p.poll() is None:
                p.kill()
                p.wait()

    def test_sweep_keeps_live_owner_young_and_open_directories(self):
        live = job_temp.create(self.root, os.getpid())
        old = time.time() - 90000
        os.utime(live, (old, old))
        young = job_temp.create(self.root, 99999999)
        opened = self.stale()
        dead = self.stale()
        child = subprocess.Popen(['sh', '-c', 'cd "$1"; sleep 10', 'sh', str(opened)], start_new_session=True)
        try:
            time.sleep(0.1)
            result = self.command('sweep')
        finally:
            os.killpg(child.pid, signal.SIGTERM)
            child.wait()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)['removed'], 1 if self.inspectable else 0)
        for path in (live, young, opened):
            self.assertTrue(path.exists())
        self.assertEqual(dead.exists(), not self.inspectable)

    def test_foreign_owner_at_root_and_inside_refused(self):
        path = self.stale()
        (path / 'tmp' / 'foreign').write_text('keep')
        # No privilege is required: the same actual tree is foreign to the injected identity.
        with patch.object(job_temp.os, 'getuid', return_value=os.getuid() + 1):
            self.assertIsNone(job_temp.owned_tree(path))
            self.assertIsNone(job_temp.remove(path, []))
        original = Path.lstat
        def foreign_child(p):
            st = original(p)
            if p.name == 'foreign':
                from types import SimpleNamespace
                return SimpleNamespace(st_uid=os.getuid() + 1, st_dev=st.st_dev)
            return st
        with patch.object(Path, 'lstat', foreign_child):
            self.assertIsNone(job_temp.remove(path, []))
        self.assertTrue((path / 'tmp' / 'foreign').exists())

    def test_symlink_target_and_cache_temp_survive(self):
        protected = self.root / 'cache-tmp'
        protected.mkdir()
        (protected / 'keep').write_text('cache dependency')
        path = self.stale()
        (path / 'tmp' / 'link').symlink_to(protected, target_is_directory=True)
        result = self.command('sweep')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(path.exists(), not self.inspectable)
        self.assertTrue((protected / 'keep').exists())

    def test_uninspectable_process_fails_closed_and_root_symlink_refused(self):
        path = self.stale()
        original_iterdir = Path.iterdir
        def denied_scan(p):
            if p == Path('/proc'):
                return iter([Path(f'/proc/{os.getpid()}')])
            if p == Path(f'/proc/{os.getpid()}/fd'):
                raise PermissionError('fixture denies process inspection')
            return original_iterdir(p)
        with patch.object(Path, 'iterdir', denied_scan):
            self.assertIsNone(job_temp.references())
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                job_temp.finish(path)
            self.assertFalse(json.loads(output.getvalue())['removed'])
        self.assertTrue(path.exists())
        link = self.root / 'alias'
        link.symlink_to(path, target_is_directory=True)
        with self.assertRaises(ValueError):
            job_temp.root_dir(link)

    def test_older_process_opening_new_job_file_blocks_finish_and_sweep(self):
        # The child starts before the path exists and receives it over a pipe later,
        # just as a persistent service can receive a new job path over IPC.
        child = subprocess.Popen([sys.executable, '-u', '-c',
            'import sys; print("ready"); name = sys.stdin.readline().strip(); '
            'f = open(name, "w"); print("opened"); sys.stdin.readline(); f.close()'],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        original_iterdir = Path.iterdir
        def selected_proc(path):
            # Isolate the regression from unrelated protected processes, while reading
            # real kernel links for the older child. Other directory reads are real.
            if path == Path('/proc'):
                return iter([Path(f'/proc/{child.pid}')])
            return original_iterdir(path)
        try:
            self.assertEqual(child.stdout.readline().strip(), 'ready')
            born = int(job_temp.identity(child.pid)[1])
            time.sleep(0.05)
            path = self.stale()
            created = int(float(Path('/proc/uptime').read_text().split()[0]) * os.sysconf('SC_CLK_TCK'))
            self.assertLess(born, created)
            target = path / 'tmp' / 'held'
            child.stdin.write(str(target) + '\n')
            child.stdin.flush()
            self.assertEqual(child.stdout.readline().strip(), 'opened')
            with patch.object(Path, 'iterdir', selected_proc):
                refs = job_temp.references()
                self.assertIsNotNone(refs)
                self.assertIn(str(target), refs)
                for operation in (lambda: job_temp.finish(path),
                                  lambda: job_temp.sweep(self.root, 86400, False),
                                  lambda: job_temp.sweep(self.root, 86400, True)):
                    output = io.StringIO()
                    with contextlib.redirect_stdout(output):
                        operation()
                    self.assertFalse(json.loads(output.getvalue())['removed'])
                    self.assertTrue(target.exists())
                child.stdin.write('close\n')
                child.stdin.flush()
                child.wait(timeout=5)
                output = io.StringIO()
                with contextlib.redirect_stdout(output):
                    job_temp.finish(path)
                self.assertTrue(json.loads(output.getvalue())['removed'])
                self.assertFalse(path.exists())
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=5)
            child.stdin.close()
            child.stdout.close()

    def test_runner_hooks_publish_and_cleanup_success_and_failure(self):
        # A tiny Linux process named like the real worker drives both actual hook scripts.
        driver = '''import ctypes, os, subprocess, sys
ctypes.CDLL(None).prctl(15, b"Runner.Worker", 0, 0, 0)
env = dict(os.environ, SOULS_TEMP_ROOT=sys.argv[1], GITHUB_ENV=sys.argv[2])
r = subprocess.run(["bash", sys.argv[3]], env=env)
assert r.returncode == 0
for line in open(sys.argv[2]):
 key, value = line.rstrip("\\n").split("=", 1)
 env[key] = value
r = subprocess.run(["sh", "-c", "echo file > \\"$TMPDIR/file\\"; exit " + sys.argv[5]], env=env)
assert r.returncode == int(sys.argv[5])
r = subprocess.run(["bash", sys.argv[4]], env=env)
sys.exit(r.returncode)
'''
        for status in ('0', '23'):
            envfile = self.root / 'github-env'
            envfile.write_text('')
            r = subprocess.run([sys.executable, '-c', driver, str(self.root), str(envfile),
                                str(SCRIPT.with_name('job-temp-start.sh')),
                                str(SCRIPT.with_name('job-temp-end.sh')), status],
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(json.loads(r.stdout)['removed'], self.inspectable)
            self.assertEqual(len(list(self.root.glob('job-*'))), 0 if self.inspectable else (1 if status == '0' else 2))


if __name__ == '__main__':
    unittest.main()
