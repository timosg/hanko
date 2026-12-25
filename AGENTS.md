# hanko

macOS tool that gives every folder its own Git identity, SSH key and glab/gh sign-in. One binary: the `hanko` command, with a Tauri app
behind `hanko app`.

## Layout

- `crates/hanko-core`: all logic. The command and the app only call `Hanko` in `src/hanko.rs`.
- `crates/hanko-cli`: the command (clap), text and `--json` output. `tests/cli.rs` runs the real binary against real git.
- `src-tauri`: the binary that ships. Tauri commands are thin wrappers around `Hanko`.
- `src/`: React 19, Tailwind v4, Base UI. `api.ts` has the types of the Tauri commands, `dev-mock.ts` the sample data for the browser.
- `docs/`: Astro/Starlight site. `more/internals.md` says what each file does; read it before larger changes.

## Commands

```sh
bun install
bun run build                      # type check and build the interface; needed before cargo builds src-tauri
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
bun run dev                        # interface in a browser with sample data
(cd docs && bun install && bun run build)
```

Run the build, tests and clippy before you call a change done. CI runs the same.

## Never touch the real configuration

`hanko` changes `~/.gitconfig`, `~/.ssh`, `~/.local/bin` and the keychain. `bun run app` and
`scripts/try.sh --real` use the real ones too: leave those to the user. Try commands only like this:

```sh
T=$(mktemp -d); HOME=$T HANKO_DATA_DIR=$T/data HANKO_KEYCHAIN=$T/none HANKO_NO_UPDATE_CHECK=1 target/debug/hanko …
```

## Rules

- **Tokens** go through stdin and into the keychain: never into arguments, files, logs or error messages.
- **Input** is validated in `profiles.rs`. Folders may contain spaces, SSH key paths may not (they end up in a shell command). Text from
  servers, repos or tools is untrusted: clean it before printing.
- **Files** of the user: only inside hanko's marked block, atomically, under the lock, with a backup first.
- **Errors**: first line says what went wrong, the next lines what to do, tool output after `forge::DETAILS`.
- **`--json`** fields, exit codes and commands are documented in `docs/src/content/docs/cli/json.md`. Do not rename or remove them casually.
- **`profiles.json`** has a version. If older versions could misread or lose a new field, raise `FORMAT` in `profiles.rs`.
- The rule for short names exists twice, in `profiles.rs` (`short_name`) and `src/lib/names.ts`. Keep them the same.

## Style

- Everything people read is in simple English: interface, output, docs, comments. "Sign in", not "log in"; "folder", not "profile".
- Commit messages are in German with Conventional Commits prefixes (`feat:`, `fix:`, `ci:`; `!` for breaking).
- Update the docs with the behaviour. Add a line under "Unreleased" in `CHANGELOG.md` for every change users notice.
- Prefer the standard library and existing helpers over new dependencies. Pin GitHub Actions to a commit hash.

## Releases

Only when the user asks. Follow `.claude/skills/release/SKILL.md`. Pushing a `v*` tag publishes; pushing `main` does not.
