# Build job temporary files

`job-temp.py` runs on Linux with Python 3.9 or later. It sets `TMPDIR`, `TMP` and `TEMP` to a unique
private job directory. The wrapper preserves the command's exit status, forwards cancellation to its process group,
ends remaining group members, and removes temporary files after success or failure. Files still referenced by a live
process are retained for the daily sweep. Every same-user process is checked, including processes started before
the job: a persistent service can open a new file after receiving its path. If any such process cannot be inspected,
cleanup refuses deletion and retains the directory; a shared host with protected processes can therefore retain all
managed temporary data until complete inspection is possible. It never reads process environments or command lines.

## Farm installation

Install `job-temp.py` beside the farm executable. Before the farm launches its command, start the shared compiler
cache with a persistent temporary directory outside the per-job root. Wrap the command after any existing `setsid`
and `nice` prefixes:

```sh
mkdir -p "$farm/sccache/tmp"
TMPDIR="$farm/sccache/tmp" sccache --start-server >/dev/null 2>&1 || true
# Replace only the existing command launch; preserve its stdin, backgrounding and watcher.
python3 "$farm/bin/job-temp.py" --root "$farm/job-temp" run -- "$@"
```

Save the original farm executable before editing and replace it atomically. Already running jobs keep their original
script. Undo by restoring that saved executable. Do not restart shared cache servers or delete their temporary folders.

## Runner installation (administrator)

Copy `job-temp.py`, `job-temp-start.sh` and `job-temp-end.sh` into an administrator-owned directory outside the
checkout. Add a dedicated systemd drop-in to each project's runner unit, substituting configured absolute paths:

```ini
[Service]
Environment="SOULS_TEMP_ROOT=<private runner temp root>"
Environment="ACTIONS_RUNNER_HOOK_JOB_STARTED=<installed directory>/job-temp-start.sh"
Environment="ACTIONS_RUNNER_HOOK_JOB_COMPLETED=<installed directory>/job-temp-end.sh"
```

Create the temporary root owned by the runner user with mode 0700. Check for existing job hooks before installing;
compose them explicitly instead of overwriting them. Reload systemd and restart only drained, idle runner services.
Never interrupt a release job to apply these hooks. Undo by removing this drop-in, reloading systemd and restarting
those services when drained again; keep temporary directories until their owning jobs have finished.

The start hook writes the three temporary environment variables plus `SOULS_JOB_TEMP` through `GITHUB_ENV`.
The completed hook uses that recorded directory even if a workflow later overrides `TMPDIR`. These hooks use the
[runner's file-command support](https://github.com/actions/runner/blob/main/src/Runner.Worker/JobHookProvider.cs).
Workflow overrides must provide their own cleanup; programs that hard-code `/tmp` cannot be redirected by `TMPDIR`.

## Daily sweep

Run a user timer separately as each project job user. Never run the sweep as root or change another user's files.
The service command is `python3 <installed directory>/job-temp.py --root <private temp root> sweep`; set its timer to
`OnCalendar=daily`, `Persistent=true`. The JSON journal entry reports removed directories, allocated bytes freed,
and skipped entries. `sweep --dry-run` previews candidates. Removal requires a recorded dead owner (boot and start
time prevent PID reuse), age of at least 24 hours, no open process references, and matching ownership throughout
the tree. Symlink targets and mounted filesystems are never traversed. A compiler cache directory is not a job.

The sweep deliberately does not infer ownership of old, unmarked shared temporary files. Those need a separate,
reviewed inventory; a live test may close a file and use it again later. Existing `.local/tmp` directories are untouched.
After one day, run the sweep and inspect its journal and the remaining managed directories. Do not report the
one-day acceptance check as passed before that observation exists.

## Verification

`python3 tools/ci/job-temp.test.py` exercises successful and failing commands, cancellation, runner hook file commands,
live owners, open files (including an older process opening a new file), unreadable process refusal,
foreign-owner rejection, symlinks and persistent cache storage on Linux. On a shared host with unreadable same-user
processes, integration fixtures require retention instead of deletion; the isolated real-process fixture also checks
that cleanup removes the directory once its last reference closes. The foreign-owner
unit fixture injects a different identity; it does not substitute for the acceptance check with an administrator-planted
file of a different real owner. Check that separately after runner installation is authorized and available.
