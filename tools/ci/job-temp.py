#!/usr/bin/env python3
"""Private per-job temporary directories and a conservative, own-user sweep (Linux)."""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time


def identity(pid):
    """Boot and start ticks avoid treating a reused PID as the original owner."""
    try:
        return [Path('/proc/sys/kernel/random/boot_id').read_text().strip(),
                Path(f'/proc/{pid}/stat').read_text().rsplit(')', 1)[1].split()[19]]
    except FileNotFoundError:
        return None


def root_dir(value):
    root = Path(value).absolute()
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    st = root.lstat()
    if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid() or st.st_mode & 0o022:
        raise ValueError('temporary root must be an owned directory, not writable by other users')
    return root.resolve()


def create(root, owner):
    path = Path(tempfile.mkdtemp(prefix='job-', dir=root))
    (path / 'tmp').mkdir(mode=0o700)
    (path / 'owner.json').write_text(json.dumps({'pid': owner, 'identity': identity(owner),
        'created_ticks': int(float(Path('/proc/uptime').read_text().split()[0]) * os.sysconf('SC_CLK_TCK'))}))
    return path


def owned_tree(path):
    """Do not cross mounts, follow symlinks, or remove a foreign-owned descendant."""
    uid, device = os.getuid(), path.lstat().st_dev
    todo = [path]
    blocks = 0
    while todo:
        entry = todo.pop()
        st = entry.lstat()
        if st.st_uid != uid or st.st_dev != device:
            return None
        blocks += st.st_blocks * 512
        if stat.S_ISDIR(st.st_mode):
            todo.extend(entry.iterdir())
    return blocks


def references(since):
    """Read paths only, never process environments or command lines (which can contain secrets)."""
    paths = []
    for proc in Path('/proc').iterdir():
        if not proc.name.isdigit():
            continue
        try:
            if proc.stat().st_uid != os.getuid():
                continue
            started = int((proc / 'stat').read_text().rsplit(')', 1)[1].split()[19])
            # An older process cannot inherit a directory that did not yet exist.
            # Shared daemons are started before create(), with separate cache storage.
            if started < since:
                continue
            for link in [proc / 'cwd', proc / 'exe', *list((proc / 'fd').iterdir())]:
                try:
                    value = os.readlink(link).removesuffix(' (deleted)')
                    if value.startswith('/'):
                        paths.append(value)
                except FileNotFoundError:
                    pass
        except FileNotFoundError:
            pass
        except PermissionError:
            # An uninspectable process of our user may own a temp directory. Fail closed.
            return None
    return paths


def remove(path, refs):
    if refs is None or any(p == str(path) or p.startswith(str(path) + '/') for p in refs):
        return None
    size = owned_tree(path)
    if size is None:
        return None
    if path.is_symlink():
        return None
    shutil.rmtree(path)
    return size


def finish(path):
    record = json.loads((path / 'owner.json').read_text())
    size = remove(path, references(record['created_ticks']))
    print(json.dumps({'event': 'job-temp-completed', 'removed': size is not None,
                      'freed_bytes': size or 0}), flush=True)


def run(root, command):
    path = create(root, os.getpid())
    env = dict(os.environ, TMPDIR=str(path / 'tmp'), TMP=str(path / 'tmp'), TEMP=str(path / 'tmp'))
    child = None
    received = None

    def forward(sig, _frame):
        nonlocal received
        received = sig
        if child:
            try:
                os.killpg(child.pid, sig)
            except ProcessLookupError:
                pass

    for sig in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        signal.signal(sig, forward)
    try:
        child = subprocess.Popen(command, env=env, start_new_session=True)
        rc = child.wait()
        return 128 + received if received else (128 - rc if rc < 0 else rc)
    finally:
        # End this job's remaining children before removing their temporary data.
        if child:
            try:
                os.killpg(child.pid, signal.SIGTERM)
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    try:
                        os.killpg(child.pid, 0)
                    except ProcessLookupError:
                        break
                    time.sleep(0.1)
                else:
                    os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            child.wait()
        finish(path)


def runner_start(root):
    # The hook's shell is short lived; Runner.Worker is its parent. Walk shell ancestry.
    owner = os.getppid()
    while owner > 1:
        status = Path(f'/proc/{owner}/stat').read_text().rsplit(')', 1)[1].split()
        if Path(f'/proc/{owner}/comm').read_text().strip().startswith('Runner.Worker'):
            break
        owner = int(status[1])
    if owner <= 1:
        raise ValueError('runner-start must run from a Runner.Worker job hook')
    path = create(root, owner)
    with open(os.environ['GITHUB_ENV'], 'a') as env:
        for key in ('TMPDIR', 'TMP', 'TEMP'):
            env.write(f'{key}={path}/tmp\n')
        env.write(f'SOULS_JOB_TEMP={path}\n')


def sweep(root, age, dry):
    now = time.time()
    counts = dict(event='job-temp-sweep', removed=0, skipped=0, freed_bytes=0, dry_run=dry)
    for path in root.glob('job-*'):
        try:
            st = path.lstat()
            if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid() or now - st.st_mtime < age:
                counts['skipped'] += 1
                continue
            record = json.loads((path / 'owner.json').read_text())
            if record['identity'] is None or identity(record['pid']) == record['identity']:
                counts['skipped'] += 1
                continue
            refs = references(record['created_ticks'])
            if refs is None or any(p == str(path) or p.startswith(str(path) + '/') for p in refs):
                size = None
            else:
                size = owned_tree(path) if dry else remove(path, refs)
            if size is None:
                counts['skipped'] += 1
            else:
                counts['removed'] += 1
                counts['freed_bytes'] += size
        except (OSError, ValueError, KeyError):
            counts['skipped'] += 1
    print(json.dumps(counts), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', required=True)
    sub = parser.add_subparsers(dest='mode', required=True)
    sub.add_parser('run').add_argument('command', nargs=argparse.REMAINDER)
    sub.add_parser('runner-start')
    sub.add_parser('runner-end')
    sweep_parser = sub.add_parser('sweep')
    sweep_parser.add_argument('--age', type=int, default=86400)
    sweep_parser.add_argument('--dry-run', action='store_true')
    args = parser.parse_args()
    root = root_dir(args.root)
    if args.mode == 'run':
        command = args.command[1:] if args.command[:1] == ['--'] else args.command
        if not command:
            parser.error('run requires a command')
        return run(root, command)
    if args.mode == 'runner-start':
        runner_start(root)
    elif args.mode == 'runner-end':
        value = os.environ.get('SOULS_JOB_TEMP')
        if value:
            path = Path(value)
            if path.parent != root or not path.name.startswith('job-'):
                raise ValueError('job temporary directory is outside configured root')
            finish(path)
    else:
        if args.age < 86400:
            parser.error('sweep age must be at least one day')
        sweep(root, args.age, args.dry_run)
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError) as error:
        print(f'job-temp: {type(error).__name__}; cleanup refused', file=sys.stderr)
        sys.exit(1)
