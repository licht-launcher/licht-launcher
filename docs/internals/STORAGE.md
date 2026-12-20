# Storage directories

## Profile directory

The profile contains `settings.json`, `licht.db` (and SQLite WAL files),
startup requests, and the launcher logs in `logs/`. It normally lives in the system data directory under
`Licht Launcher`. The content-directory move checkpoint is stored in `licht.db`.

Set **`LICHT_DATA_DIR`** before starting the launcher to use a different profile.
Its value must be an absolute path without `..` components. An empty or invalid
value is an error. The launcher uses the specified directory directly, without
adding another `Licht Launcher` subdirectory.

An overridden profile does not import settings, databases, or content from the
normal or legacy profile. A new profile starts with defaults. Its own saved
application-directory setting still applies. This allows an isolated test run to
use an empty temporary directory.

PowerShell:

```powershell
$env:LICHT_DATA_DIR = 'D:\LichtTestProfile'
& 'C:\path\to\licht.exe'
```

Linux:

```sh
LICHT_DATA_DIR=/absolute/path/to/test-profile /path/to/licht
```

## Legacy profile migration

Version 0.2.3 and earlier kept the profile in the platform project directory
(`%APPDATA%\Licht\Licht Launcher\data` on Windows). When the new profile has no
`licht.db` and the legacy profile exists, startup copies and SHA1-verifies its
game files, instances, and content metadata, remaps stored paths, and publishes
`licht.db` last. A custom game directory from the legacy settings moves from
`<chosen>/Licht Launcher` to `<chosen>/Licht Launcher/data`.

After the profile is ready, startup removes the legacy copy and shows this step
on the startup screen. Only files whose copy still matches are removed, then
`licht.sqlite`, its WAL files, and `settings.json`, then the folders this leaves
empty, up to `%APPDATA%\Licht`. Files that changed since the copy or were never
copied stay in place. A cleanup error is logged and does not stop the launcher;
the legacy `settings.json` or `licht.sqlite` remains, so the next startup retries.

Version 0.2.3 described each instance only with the `instance.json` in its
folder. Once per instances directory, startup registers each folder that has
that file and no SQLite profile, removes the imported file, and moves its
`icon.png` into the icon cache. This also recovers instances that 0.3.0 copied
without registering. Folders that already have a profile keep it, and a profile
file that cannot be read is logged and left in place.

## Settings storage

`settings.json` holds only what the launcher reads before the database opens:
theme, language, hardware acceleration, window behavior, and automatic
updates. Every other setting is a single row in the `settings` table of
`licht.db`. That row also records the chosen application directory, the content
root currently in use, and any move in progress. An older `settings.json` that
still holds those values is read until the next startup moves them into the
database.

## Application directory setting

Content relocation described in this section is pending in
[PR #168](https://github.com/licht-launcher/licht-launcher/pull/168); it is not yet
available on `main`.

**Settings → Downloads → Application directory** chooses the content location.
The default layout is:

```text
<profile>/
  settings.json
  licht.db
  logs/       # launcher logs, one file per launch, 30 most recent kept
  data/       # game files and managed Java runtimes
  instances/  # instance files, mods, saves, and other user content
  cache/      # content caches and profile operational files
```

For a custom choice, content lives under `<chosen>/Licht Launcher/`, with `data`,
`instances`, and the content caches (`cache/icons` and `cache/content-metadata`).
Profile operational files, player-head caches, settings, and the database remain
in the profile directory. Changing the executable's installation location does
not change either directory.

The selected destination is saved immediately, but the running process continues
using its original directories. On the next startup, before services start, the
launcher copies and SHA1-verifies the content, remaps persisted instance, Java,
native-cache, modpack, and download paths, and then removes verified source files.
Clearing the setting moves content back to the default location.

Different files at an existing destination cause an error; they are not
overwritten. The source is retained until its destination has been verified.
Directories must not overlap, and linked directories/files are not followed.
The previous content directory must be available when copying begins.

The checkpoint allows copying, database remapping, and cleanup to be retried
after an interrupted startup. Resolve any reported destination conflict before
retrying. Once copying has completed, finish the pending move before selecting
another destination. The first
startup of an existing installation records its current content directory without
moving it.

## Persistence

The profile's `licht.db` stores instance profiles, last-played metadata, download
jobs, artifact associations, recovery state, remembered account UUIDs, and the store
origin of content installed into instances. Tokens
remain in the OS keyring; see [Microsoft authentication](../integrations/MICROSOFT.md).

### Database service

`store/service.rs` owns an asynchronous dispatcher and a persistent SQLx SQLite
connection. SQLx runs SQLite's blocking API on its own worker. Cloneable
`DatabaseClient` handles submit typed requests through a FIFO queue with capacity
for 64 pending operations; a full queue applies asynchronous backpressure.

`store/repositories/` owns parameterized SQL, row mapping, validation, and
transactions. Filesystem operations and destination locks stay outside the
repositories. Persistence APIs are asynchronous; callers await their results.
Tests use real temporary SQLite databases without build-time database metadata.

Accepted requests finish even if their caller stops awaiting them. SQL errors
return to the caller; errors without a remaining caller are logged without query
parameters or stored values. Shutdown suspends downloads, stops admission, drains
accepted requests, and awaits dispatcher and connection closure. Dropping the
service owner signals shutdown, but explicit shutdown is needed to await it and
receive close errors.

The database uses schema version 15 and a five-second busy timeout. Up-to-date
schema checks avoid a writer transaction; migrations recheck the version inside
their transaction. Standalone persistence functions also use SQLx repositories
and explicitly close their short-lived connections.

### Instance profiles

The `instances` table is keyed by `(instances_directory, instance_folder)`.
Profile settings have dedicated columns; JVM argument lists and optional
installation selection/state use JSON columns. Reads and writes share validation.
An asynchronous mutation lock prevents settings edits and background preparation
from overwriting each other's changes.

For a modpack instance, the installation JSON may also hold `modpack`: the pack's
name, author, installed version name and that version's release date, so the
Content tab can show them without a network request. A store install records what
the store reports, after the pack archive downloads. A pack imported from a file
records what its `modrinth.index.json` or `manifest.json` declares, with no release
date. The field is optional: instances installed before it existed, and installs
whose details could not be read, have none, and the UI falls back to asking the
store or to the pack's source.

Changing the base of a ready instance that is not linked to a modpack (Edit base)
writes the new platform and game version as the installation source in the
`preparing` state, and keeps the replaced launch version and source in
`previousBase`. A `changeBase` download job then installs the loader profile and
game files, sets the new launch version and marks the instance ready, which clears
`previousBase`. Cancelling that job puts the previous version and source back; it
never removes the instance. Until then a failed change waits to be retried or
cancelled, and the instance cannot launch.

Changing a linked store pack's version works the same way with a `changeVersion`
job: the new version id goes into the installation source, the instance waits in
the `installing` state, and `previousBase` also keeps the pack's `modpack` details.
Cancelling puts the previous version, source and details back, but only until the
job starts replacing content. Just before it removes the previous version's files,
it records in `previousBase.disabledContent` the pack files the user had disabled;
from then on a cancel leaves the change waiting for Play to finish it, and the
finished change disables those files again in the new version.

A job started for an instance with a change waiting (after a crash, or a failed
restore) always runs as that change, never as a first install, so cancelling it can
never remove the instance.

Deleting a profile and its modpack index is one database transaction after
filesystem cleanup succeeds. Missing registered directories are omitted from the
list. Duplication copies game files and creates a separate database profile,
without copying obsolete root profile files or the installation workspace.

New instances never write `instance.json`. Apart from the one-time import of
legacy profiles described above, profile files are neither imported nor
removed, and folders without a SQLite profile are not automatically registered. The CLI can still launch an unregistered game directory using global
settings. Legacy game-directory behavior is described in
[Compatibility](COMPATIBILITY.md#launchwrapper-game-directory).

### Modpack indexes

Resolved pack files are keyed by `(instances_directory, instance_folder)`, like
instance profiles. Modrinth packs use `modpack_indexes`, `modpack_dependencies` and
`modpack_files` (SHA1 and SHA512 required). CurseForge packs use `curseforge_files`:
one ordered row per file with the CDN URL, an optional SHA1 and MD5 (at least one is
required), size, project and file ids, names and the `required` flag.

Both kinds of pack also record, in `modpack_override_files`, the instance-relative
path of every file they copied from their overrides folders (`overrides/` and
`client-overrides/` for Modrinth, the manifest's overrides folder for CurseForge).
Together with the index rows, these paths tell content the pack installed apart
from content the user added. Instances installed before schema version 15 have no
override rows until the pack is installed again.

Deleting or duplicating an instance deletes or copies all of these rows, and a
content-directory move rewrites their `instances_directory`. Starting a new install
clears them before the pack is imported again. Unlinking a ready instance from its
pack deletes them and then clears the instance's installation, leaving its files in
place. Reinstalling a store pack downloads its archive first; only then does it
delete the `mods`, `resourcepacks` and `shaderpacks` folders and import the pack
again, which replaces these rows; until then Repair can still restore the old pack. The instance stays ready throughout, and a cancelled or
failed reinstall never removes it, unlike a cancelled first install. Changing the
pack's version also downloads first, but then deletes only the content files
(`mods`, `resourcepacks`, `shaderpacks`) these rows list, enabled or disabled, and
the folder packs that leaves empty, so content the user added stays.

Builds up to v0.2.3 kept these lists in the instance folder. The next time the
pack files are installed or repaired, a leftover `licht-modpack.json` is imported
into the Modrinth tables and a leftover `licht-curseforge.json` into
`curseforge_files`, then the file is removed. Stored rows always win: a file is only
imported when the instance has no rows of either kind, and neither kind of pack may
write the other's file. A `licht-modpack.json` also waits while a
`licht-curseforge.json` is present, so the CurseForge import decides that instance.
A file that another run already removed counts as removed. An invalid file fails the
job and is kept. If the file cannot
be removed, the import is undone and the job fails, so rows and file never coexist.

### Installed content origins

Installing a store version into an instance (a mod, resource pack or shader)
records where its file came from in `instance_content_sources`, keyed by
`(instances_directory, instance_folder, relative_path)`. Each row holds the store
(`modrinth` or `curseforge`), the project and version ids, and the SHA1 of the
installed file. `relative_path` uses the file's enabled name (`mods/sodium.jar`),
so disabling the file does not change its row.

A row describes the file at its path only while that file still has the recorded
SHA1; readers ignore a row whose file is gone or changed. Installing again at the
same path replaces its row. Installing a mod skips each required dependency whose
project has an unchanged recorded file of the same store in the instance, enabled
or not. The other jars in `mods` are hashed and looked up in that store (SHA1 on
Modrinth, fingerprint on CurseForge), and the projects it recognizes are skipped
too; nothing is recorded for them. Checking for updates reads the same rows:
only files still unchanged are checked, against their recorded version id.
Installing another version of a project deletes the
unchanged files of its other recorded versions in that instance and their rows, in
the same transaction as the new row; when every replaced file was disabled, the new
one is placed disabled too; a file under the new name is moved aside
while the new one downloads and put back if that fails. Deleting or duplicating an instance deletes or copies
its rows, and a content-directory move rewrites their `instances_directory`.
Removing or toggling content leaves rows untouched. Content added before schema
version 16, or added by hand, has no row.

## Verification

Offline relocation tests use temporary directories:

```sh
cargo test -q -p licht-core --lib store::layout::relocation
cargo test -q -p licht-core --lib store::cache::override_tests
pnpm vitest run src/features/settings/sections/downloads-section.test.tsx
```
