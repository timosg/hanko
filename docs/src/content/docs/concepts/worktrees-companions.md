---
title: Worktrees and companions
description: Identity and sign-in for repos outside your folders.
sidebar:
  order: 5
---

## Git worktrees

A worktree can be anywhere. The **main repo's folder** always applies, with nothing to set up:

```sh
cd ~/code/work/shop
git worktree add ~/worktrees/shop-fix
cd ~/worktrees/shop-fix
hanko which    # the identity of "work"
gh pr list     # signed in as in "work"
```

Git compares its `gitdir:` rules with the Git folder, and for a worktree that is in the main repo. The wrappers for glab and gh do the
same, even if the worktree is inside a different hanko folder. If the main repo is not in any folder, glab and gh use the sign-in of the
folder that contains the worktree.

:::note
If you set up the wrappers with an earlier version, run `hanko shell install` once or open `hanko app`.
:::

## mate companions

This section matters only if you use mate. A mate companion is a Git repo of its own, usually in `~/.mate/companions/` and therefore
outside your folders. hanko assigns it to a folder **automatically** as soon as the match is clear. Identity, SSH key and glab/gh sign-in
then come from that folder, also in the companion's worktrees.

- The **Git server** decides: a companion belongs to the folder that is set up for the server in its `origin` (`--gitlab` or `--github`,
  "Server" in the app). Which repos lie in the folder does not count, because an unpacked archive could bring any number of them. For a
  companion on a server no folder is set up for, `hanko link` only makes a suggestion.
- If **exactly one** active folder matches, hanko assigns the companion. If several match, such as two folders with GitHub repos, you
  decide: `hanko link` shows the command. Folders that are not active yet do not count.
- hanko assigns only companions from mate's own list (`~/.mate/config.yaml`). A `.mate/companion` link inside a repo may come from someone
  else's repo, so it affects only the suggestion.
- If you have a rule of your own for the companion, it stays, even if it only sets the SSH key or is in `~/.config/git/config`.
- When you add, change or remove an active folder, hanko checks its own assignments again. If a companion then matches several folders, it goes back
  to your default identity and hanko tells you. Anything you assigned yourself with `hanko link` stays.

This happens when you open `hanko app`, run `hanko` (the overview, without `--json`), or set up or change a folder. hanko therefore
notices a new companion only after one of these steps.

```sh
hanko link                                         # all companions and their folders
hanko link work ~/.mate/companions/shop-companion  # assign one yourself
hanko unlink ~/.mate/companions/shop-companion     # take it out; hanko will not assign it again
```

`hanko link <folder> <path>` works with any folder, not just companions. If `<path>` leads through a symlink, hanko
assigns nothing: the link may come from someone else's repo. It shows where the link goes, and you enter that path instead. hanko looks for repos up to three levels deep in your folders.
