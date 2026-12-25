---
name: release
description: Release a new version of hanko - changelog, version bump, tag, GitHub release, Homebrew tap and docs site. Use only when the user explicitly asks to release, publish or prepare a hanko version.
argument-hint: "[version, e.g. 0.5.0] [prepare]"
---

# Release hanko

Arguments: `$ARGUMENTS`. With `prepare`, or if the user only wants to prepare, stop after step 3 without committing.

Pushing the tag publishes to everyone and cannot be taken back cleanly. **Ask for confirmation before step 5**, even if the user started
this skill. That one confirmation covers steps 5 to 8.

## 1. Check the starting point

```sh
git fetch origin --tags && git status -sb && git tag --sort=-v:refname | head -3
gh run list --workflow ci.yml --branch main --limit 1
```

Continue only on `main`, in sync with `origin/main`. If there are uncommitted changes, show them and ask what to do with them.

## 2. Changelog and version

Read every change since the last tag: `git log --format='%h %s%n%b' <last tag>..HEAD`. Where a message is unclear, read the diff.

Complete "Unreleased" in `CHANGELOG.md`:

- Sections in this order, only those with content: Breaking, Added, Changed, Fixed, Security.
- Only what users notice, in simple English, from their point of view. No refactoring, CI or test changes, no commit hashes.
- Breaking entries say what to do. Mention changes to `--json` output, exit codes, file formats and whether going back to the old version works.
- Security fixes: say what was affected and that people should update. No instructions for an attack.
- Check each entry against the code. Do not invent any.

If the user named no version, choose it: at 0.x, breaking or added → minor, otherwise patch. From 1.0 on, breaking → major, added → minor,
otherwise patch. 1.0.0 itself is the user's decision.

## 3. Bump and test

```sh
scripts/bump.sh <version>
scripts/changelog.sh <version>     # the text of the release
git diff --stat                    # CHANGELOG.md, Cargo.toml, Cargo.lock, package.json, src-tauri/tauri.conf.json
bun install --frozen-lockfile && bun run build
```

Then in parallel: `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`(cd docs && bun install --frozen-lockfile && bun run build)`, `bun audit` and `bun run secrets`. `Cargo.lock` may only change the versions of
hanko's own three crates. Fix failures before you go on; do not skip a check.

## 4. Commit and wait for CI

Commit as `chore: Version <version>` and push `main`. Wait in the background for the CI run of exactly this commit
(`gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)"`, then `gh run watch <id> --exit-status`). It takes about 15 minutes.

## 5. Confirm, then tag

Show the user the version, the changelog text and the CI result. Ask whether they have tried this state with `scripts/try.sh` and
`scripts/try.sh --real` (run neither `--real` nor `--restore` yourself), and whether to publish. After a yes:

```sh
git tag v<version> && git push origin v<version>
```

Watch the run of `release.yml` in the background, about 25 minutes. If the job `tap` waits for approval, tell the user: only they can approve it.

**If it fails:** as long as `gh release view v<version>` finds nothing, fix the cause on `main`, wait for CI, then delete the tag here and on
GitHub and set it again. If the release exists, never move the tag or replace its files: fix it in a new patch version.

## 6. Verify the release

In a new temporary folder:

```sh
gh release view v<version>         # text and three files: two archives and hanko.rb
gh release download v<version>
for f in hanko-*.tar.gz; do gh attestation verify "$f" --repo timosg/hanko; done
shasum -a 256 hanko-*.tar.gz       # both must be in hanko.rb
```

## 7. Homebrew tap

Users get the version only once its formula is in the tap. The workflow pushes it if `TAP_DEPLOY_KEY` is set. Check:

```sh
gh api repos/timosg/homebrew-tap/contents/Formula/hanko.rb --jq .content | base64 -d | grep ' version '
```

If it still has the old version, clone `timosg/homebrew-tap` into the temporary folder, copy the verified `hanko.rb` to `Formula/hanko.rb`,
look at the diff (only version, URLs, checksums and wanted changes from `scripts/formula.sh`), commit as `hanko <version>` and push.

Then run `brew update && brew info timosg/tap/hanko`. Do not upgrade the user's own hanko; offer it.

## 8. Docs site

```sh
gh workflow run docs.yml --ref main
```

Wait for the run and check that https://timosg.github.io/hanko/ answers. This comes last, so the site never describes a version nobody can
install.

## 9. Report

Say briefly what is live, with links to the release and the site, and name anything that was skipped or failed.
