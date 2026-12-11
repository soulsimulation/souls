import importlib.util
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
            self.assertEqual(list(self.root.iterdir()), [])
            self.assertTrue(json.loads(r.stdout)['removed'])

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
            self.assertTrue(json.loads(stdout)['removed'])
            self.assertEqual(list(self.root.glob('job-*')), [])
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
        self.assertEqual(json.loads(result.stdout)['removed'], 1)
        for path in (live, young, opened):
            self.assertTrue(path.exists())
        self.assertFalse(dead.exists())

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
        self.assertFalse(path.exists())
        self.assertTrue((protected / 'keep').exists())

    def test_uninspectable_process_fails_closed_and_root_symlink_refused(self):
        path = self.stale()
        self.assertIsNone(job_temp.remove(path, None))
        link = self.root / 'alias'
        link.symlink_to(path, target_is_directory=True)
        with self.assertRaises(ValueError):
            job_temp.root_dir(link)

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
            self.assertTrue(json.loads(r.stdout)['removed'])
            self.assertEqual(list(self.root.glob('job-*')), [])


if __name__ == '__main__':
    unittest.main()
