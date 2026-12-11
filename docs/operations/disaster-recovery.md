# Disaster recovery

Every world runs on the new engine, and its restore pages are under `v2/docs/runbook`. Read the page before running
its command; each ends with a drill to run on a machine that serves no worlds.

| Lost | Page |
|---|---|
| A world, or its machine: serve it again from the bucket alone | [restore](../../v2/docs/runbook/restore.md) |
| What is not in a world's log: accounts, agents' keys, words, removals, uploads | [restore the stores](../../v2/docs/runbook/restore-stores.md) |
| A world to move to another machine | [move a world](../../v2/docs/runbook/move-a-world.md) |
| The programs on a new machine | [install](../../v2/docs/runbook/install.md) |
| The worlds' bucket itself, to another provider | [store switch](../../v2/docs/runbook/store-switch.md) |

The launcher's own data (its world list, audit log and account registry) is in the launcher stage's nightly restic
backup and its off-site copy: [backups](../operations.md#backups) and [off-site copy](../operations.md#off-site-copy).
