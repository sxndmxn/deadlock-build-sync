# Steam cache backup and recovery

`sync` and `install` make a verified backup before each write to Steam.

## Restore a backup

Close Deadlock before you restore a backup.
Use `deadlock-build-sync restore` for the latest successful installation.
Use `deadlock-build-sync restore --backup-id DIRECTORY_NAME` for an older backup.

Find the directory name under `$XDG_STATE_HOME/deadlock-build-sync/backups/ACCOUNT_ID/`.
The default state directory is `~/.local/state`.
Specify only the directory name.
The CLI checks the account, cache path, timestamp, file format, and SHA-256 digest.
Use the explicit option for a backup that predates installation status records.

## Backup states and automatic recovery

Each backup starts in the `prepared` state. It becomes `pending` when the CLI records the exchange file.
The CLI uses an atomic file exchange for an existing cache. The filesystem must support this operation.
The CLI checks the displaced file against the backup.
It retains that file separately because another process can still write through an open file descriptor.
The manifest records its location in `displaced_path`. The usual name is `displaced-cache.kv3`.
If a hard link is unavailable, keep the exchange file at the reported path.
Restore always uses the verified copy of `cached_hero_builds.kv3`.
If another writer changed the cache, the CLI keeps the displaced data and reports the affected paths.
If an installation fails after the exchange, the CLI puts the original cache back.
It first makes a backup of the replaced cache with the operation `automatic_recovery`.
If this recovery also fails, the CLI keeps the backups and names the files to check.
The recovery does not change a cache that another program wrote, and it does not write while Deadlock runs.
A cancellation before exchange leaves an aborted backup. The CLI never overwrites an existing file when restoring a missing cache.
New backup directories use mode `0700`. New backup files use mode `0600`.

## Recover an interrupted exchange

1. Close Deadlock and Steam.
2. Copy the live cache, the entire backup directory and the reported exchange file to separate storage.
3. Verify the Steam account and destination path against `manifest.json`.
4. Compare the SHA-256 digests with `cache_sha256` and `replacement_sha256`.

The CLI reconciles an exact pair automatically on the next install or restore.
If the files contain a third version, keep all copies.
Identify the intended version before you continue.
Move the unresolved backup directory outside the account backup directory with its manifest intact.
Keep the exchange file until you verify the recovered cache.
Never mark an uncertain replacement as committed.

Use UTF-8 paths for the cache, state and artifacts.
An older manifest with the replacement character `U+FFFD` can refer to more than one path.
Verify the original account and path from independent records.
Verify the saved cache digest before manual recovery.
Keep the original backup intact. Do not use a guessed path.
