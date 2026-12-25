---
title: Development
description: Run hanko from source, test it and publish a release.
sidebar:
  order: 3
---

## Get started

```sh
bun install
bun run app                       # run the app from source, with hot reload
bun run dev                       # open the interface in a browser, with sample data
bun run tauri build               # → target/release/hanko, command and app in one file
cargo run -p hanko-cli -- status  # run the command from source
cargo test --workspace            # Rust tests, with real git in a temporary HOME
```

Before a release, try the app once with an empty test home and once with your own folders:

```sh
scripts/try.sh                    # empty test home, deleted afterwards
scripts/try.sh --real             # your real folders, after a backup
scripts/try.sh --restore          # back to how it was before
```

The backup does not cover tokens in the keychain: if you sign in or out while testing, that stays.

Some tests need the network and the keychain, so they run only on request. They check that invalid tokens are rejected:

```sh
GIM_TEST_HOST=gitlab.com cargo test -p hanko-core glab::tests -- --ignored
cargo test -p hanko-core gh::tests -- --ignored
```

With a separate `HOME` and data folder, you can try the command without touching your real configuration:

```sh
HOME=$(mktemp -d) HANKO_DATA_DIR=/tmp/hanko-test cargo run -p hanko-cli -- add ~/code/x --email a@example.org --name A
```

Every pull request runs the tests, clippy and the build, plus `cargo audit` and `bun audit`. The two audits also run every week and before
every release, and so does the search for secrets.

### Search for secrets

Two tools look for tokens and keys committed by mistake: [secretlint](https://github.com/secretlint/secretlint) in the current files,
[betterleaks](https://github.com/betterleaks/betterleaks) in the whole history of the current branch. Neither sends what it finds anywhere.

```sh
brew install betterleaks          # once; secretlint comes with bun install
bun run secrets                   # both, or secrets:files and secrets:history
```

If one finds a real secret, revoke it first: deleting the line does not remove it from the history. If the value is made up, for example in a
test, add exactly that value to `.secretlintrc.json` and its fingerprint to `.betterleaksignore`.

## Project layout

hanko is a Cargo workspace with three crates:

| Crate | |
|---|---|
| `crates/hanko-core` | Everything hanko does, without an interface: gitconfig, folders, SSH, glab/gh, checks, uninstalling |
| `crates/hanko-cli` | The `hanko` command (clap), with text or `--json` output |
| `src-tauri` | The `hanko` that ships: the command, plus the app behind `hanko app` |

The interface in `src/` uses React 19, Tailwind v4, Base UI and motion. [Internals](../internals/) lists what each file does.

## Releases

Describe changes under "Unreleased" in `CHANGELOG.md` as you make them. For a release, set the version, commit, wait for the tests on `main`,
then push the matching tag:

```sh
scripts/bump.sh 0.5.0             # version in all files, and the heading in the changelog
git commit -am "chore: Version 0.5.0" && git push origin main
git tag v0.5.0 && git push origin v0.5.0
```

In Claude Code, `/release` takes you through all steps, including the Homebrew tap and this site.

`.github/workflows/release.yml` runs the tests, checks the dependencies for known vulnerabilities and builds for Apple silicon and Intel. It
then creates the release with the text from `CHANGELOG.md`, the archives, a provenance attestation and the Homebrew formula. If the audit finds a vulnerability or
the search finds a secret, there is no release.

### Update the Homebrew tap

hanko looks for new versions in the tap, not in the releases. Users see a release only once its formula is there.

Without further setup, copy `hanko.rb` from the release to `Formula/` in `timosg/homebrew-tap`. To have the workflow do this, set up a
deploy key once:

1. Create a key pair: `ssh-keygen -t ed25519 -N "" -f tap_key`.
2. Add `tap_key.pub` to the tap repo as a *deploy key* with write access.
3. In `timosg/hanko`, create the environment `homebrew-tap` under *Settings → Environments*. Add yourself as a *required reviewer* and
   allow only `v*` tags.
4. Save the contents of `tap_key` there as the secret `TAP_DEPLOY_KEY`. As a repo secret, every workflow would get it without approval.

## This documentation

The site is in `docs/` and built with [Astro](https://astro.build) and [Starlight](https://starlight.astro.build).

```sh
cd docs
bun install
bun run dev       # http://localhost:4321/hanko/
bun run build     # → docs/dist
```

Publish the site on GitHub Pages after a release, so that it matches the version people can install: `gh workflow run docs.yml`. In the repo, *Settings → Pages → Source* must be set
to "GitHub Actions".
