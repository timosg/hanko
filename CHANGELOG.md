# Changelog

What changes for people who use hanko. Newest version first. While hanko is at 0.x, a new minor version can contain breaking changes.

Versions up to 0.4.0 are described in the [releases on GitHub](https://github.com/timosg/hanko/releases).

## Unreleased

### Breaking

- The app and the command output are now in English. Scripts that read the German text need to change; use `--json` instead.
- `profiles.json` has a new format with a version number. hanko converts it with the next change. After that, hanko 0.4.0 and older stop
  with an error and leave the file as it is.
- `--json`: `loginError` of `hanko add` is now an object with `message`, `hint` and `details` instead of text.
- `--json`: `hanko remove` now needs `--yes`, like `hanko uninstall`.

### Added

- Folders can contain spaces, for example `~/code/My Projects`. hanko makes the short name from it (`My-Projects`). Paths of SSH keys still
  cannot contain spaces.
- `--json`: errors are one line of JSON on stderr.
- `--json`: `hanko status` says in `authError` why a sign-in could not be checked.
- The documentation lists the exit codes, the JSON output of every command and what will stay the same from 1.0 on.

### Fixed

- `hanko add --json` reported `"applied": false` for a folder that was active.
- hanko no longer gives up when macOS takes about ten seconds to start `git`, and says so if a program does time out.
