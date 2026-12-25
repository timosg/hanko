# Changelog

What changes for people who use hanko. Newest version first. While hanko is at 0.x, a new minor version can contain breaking changes.

Versions up to 0.4.0 are described in the [releases on GitHub](https://github.com/timosg/hanko/releases).

## Unreleased

## 0.5.0 – 2026-12-25

### Breaking

- The app and the command output are now in English. Scripts that read the German text need to change; use `--json` instead.
- `profiles.json` has a new format with a version number. hanko converts it with the next change. After that, hanko 0.4.0 and older stop
  with an error and leave the file as it is.
- `--json`: `loginError` of `hanko add` is now an object with `message`, `hint` and `details` instead of text.
- `--json`: `hanko remove` now needs `--yes`, like `hanko uninstall`.
- `--json`: errors are now one line of JSON on stderr instead of text.

### Added

- Folders can contain spaces, for example `~/code/My Projects`. hanko makes the short name from it (`My-Projects`). Paths of SSH keys still
  cannot contain spaces.
- `--json`: `hanko status` says in `authError` why a sign-in could not be checked.
- The documentation lists the exit codes, the JSON output of every command and what will stay the same from 1.0 on.

### Changed

- The app and `hanko add` now set up a folder in exactly the same way. If creating the key or activating fails in the app, no half-finished
  folder is left, and you can go back to the form. A failed sign-in keeps the folder, as before.
- `hanko add --new-key` uses a private key that exists already even if its `.pub` file is missing. `publicKey` is then `null` with `--json`.

### Fixed

- The app did not say why if a new folder could not be saved.
- If only the sign-in of `hanko add --login-from` fails, hanko still assigns the mate companions right away.
- `hanko add --json` reported `"applied": false` for a folder that was active.
- `hanko add --new-key` reported success if only the `.pub` file of the key was there. It now says that the private key is missing.
- `hanko remove` checks the mate companions again right away, not only with the next `hanko`.
- Folders whose umlauts or accents macOS stores as two characters (`u` and `¨`) were refused. They now work, however you type them.
- hanko no longer gives up when macOS takes about ten seconds to start `git`, and says so if a program does time out.
