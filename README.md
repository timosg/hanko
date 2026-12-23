# hanko 判子

**The right Git identity in every folder. No switching.**

A commit in a work project, signed with your private email address. To prevent that, tell hanko once per folder who you are there:

| | `~/code/work` | `~/code/oss` |
|---|---|---|
| **Commits as** | `mara@work.example` | `mara@users.noreply.github.com` |
| **SSH key** | `id_ed25519_work` | `id_ed25519_oss` |
| **Signed in to** | GitLab (`glab`) | GitHub (`gh`) |

From then on you just change folders. Name, email, key and sign-in change with you.

A *hanko* is the Japanese name seal people use where others would sign. This one gives each of your folders its own seal.

> hanko runs on macOS. The documentation is in English, but the app and the command output are currently in German.

## Install

With Homebrew, once the first [release](https://github.com/timosg/hanko/releases) is out:

```sh
brew install timosg/tap/hanko
```

<details>
<summary>Build from source</summary>

You need [Rust](https://rustup.rs), [Bun](https://bun.sh) and the Xcode Command Line Tools.

```sh
git clone https://github.com/timosg/hanko.git
cd hanko
bun install
bun run tauri build        # → target/release/hanko
mkdir -p ~/.local/bin && install -m 755 target/release/hanko ~/.local/bin/hanko
```

`~/.local/bin` must be in your `PATH`. To build only the command, without the app, run `cargo install --path crates/hanko-cli`. That
needs only Rust.

</details>

If you download the archive with a browser instead, macOS blocks hanko because it is not signed with a Developer ID. The
[installation guide](https://timosg.github.io/hanko/start/installation/) shows how to verify and unblock it.

## Get started

```sh
# 1. Set up a folder with a new SSH key and a GitLab sign-in
hanko add ~/code/work --email you@work.example --new-key --gitlab gitlab.work.example

# 2. Copy the public key and add it to your Git server under "SSH Keys"
hanko key work --copy

# 3. Enter your access token (the input stays hidden)
hanko login work

# 4. Use the folder's sign-in for glab and gh in your terminal (once)
hanko shell install

# 5. Check that email, SSH and sign-in work
hanko check work
```

Prefer clicking? `hanko app` opens the same thing in a window. The terminal and the app always show the same state.

Already have your own `includeIf` rules in `~/.gitconfig`? hanko lists them and leaves them alone until you take them over with
`hanko adopt`.

## Commands you will use most

| Command | |
|---|---|
| `hanko` | Show all folders with identity, key and sign-in |
| `hanko which` | Show which identity applies here |
| `hanko add <folder>` | Set up a folder |
| `hanko edit <folder>` | Change a folder |
| `hanko login <folder>` | Sign in to `glab` or `gh` for this folder |
| `hanko check <folder>` | Check email, SSH and sign-in |
| `hanko global set` | Set the identity for all other folders |
| `hanko app` | Open the app |
| `hanko uninstall` | Undo everything |

`hanko --help` lists every command, and `--json` gives machine-readable output. See the
[command reference](https://timosg.github.io/hanko/cli/commands/).

## What hanko changes on your Mac

- **Git:** hanko writes standard `includeIf` rules into its own marked block in `~/.gitconfig`. Nothing runs in the background.
  hanko makes a backup before every change.
- **Outside that block,** hanko changes something only when you set your default identity or adopt a rule of your own.
- **Tokens** live in the macOS keychain, never in a file or a log. Before saving a token, hanko asks the server whether it is valid.
- **`glab` and `gh`** are signed in only inside your folders once you have run `hanko shell install`. On GitHub, every folder has its
  own token. On GitLab, all folders on the same server share one account.
- **The way back:** `hanko uninstall` first shows what will happen, then undoes everything. SSH keys and backups stay.

Read more about [~/.gitconfig](https://timosg.github.io/hanko/concepts/gitconfig/),
[glab and gh per folder](https://timosg.github.io/hanko/concepts/glab-gh/),
[worktrees and companions](https://timosg.github.io/hanko/concepts/worktrees-companions/) and
[security](https://timosg.github.io/hanko/more/security/).

## Develop

```sh
bun install
bun run app                # run the app from source
bun run dev                # open the interface in a browser, with sample data
cargo test --workspace     # run the tests, with real git in a temporary HOME
```

[Development](https://timosg.github.io/hanko/more/development/) explains the project layout and releases.
[Internals](https://timosg.github.io/hanko/more/internals/) covers what hanko does under the hood.

Found a vulnerability? Report it privately as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). Every release includes the licenses of the bundled packages and fonts in `THIRD-PARTY-LICENSES.txt`.
