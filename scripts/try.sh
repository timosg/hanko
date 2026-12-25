#!/bin/sh
# Builds the current code and tries it before a release:
#   scripts/try.sh             opens the app in an empty test home, deleted afterwards
#   scripts/try.sh --real      opens it with your real folders, after a backup
#   scripts/try.sh --restore   puts everything back as it was before the first --real
# What follows (e.g. `--real list`) goes to the `hanko` command instead of opening the app.
#
# The backup holds hanko's data folder, ~/.gitconfig and the files it includes, the shell files and
# the links in ~/.local/bin. Not in it: tokens in the keychain, global glab/gh sign-ins, SSH keys.
set -eu
umask 077
repo=$(cd "$(dirname "$0")/.." && pwd)
new=$repo/target/try/hanko
data="$HOME/Library/Application Support/io.github.timosg.hanko"
# Not in target/, which `cargo clean` deletes.
store="$HOME/Library/Application Support/io.github.timosg.hanko-try"
backup=$store/backup

fail() { echo "$*" >&2; exit 1; }

build() {
  cd "$repo"
  echo "Building $(git log -1 --format='%h %s')$([ -z "$(git status --porcelain)" ] || echo ' (plus uncommitted changes)')"
  bun install --frozen-lockfile --ignore-scripts
  bun run tauri build --debug --no-bundle
  mkdir -p target/try
  # A copy: `cargo run -p hanko-cli` replaces target/debug/hanko with one that has no window.
  cp target/debug/hanko "$new.tmp" && mv "$new.tmp" "$new"
  cd "$HOME"
}

window_closed() {
  [ ! -e "$data/app.lock" ] || /usr/bin/lockf -k -s -t 0 "$data/app.lock" true || fail "hanko is open. Please close the window first."
}

default_data() {
  [ -z "${HANKO_DATA_DIR:-}" ] || fail "HANKO_DATA_DIR is set. This works only with the usual data folder."
}

# Files that hanko may change, one absolute path per line, whether they exist or not.
files() {
  printf '%s\n' "$HOME/.gitconfig"
  for f in "$HOME"/.gitconfig-*; do [ ! -f "$f" ] || printf '%s\n' "$f"; done
  /usr/bin/git config --file "$HOME/.gitconfig" --get-regexp '^include(if\..*)?\.path$' 2>/dev/null | sed 's/^.*\.path //' | while IFS= read -r f; do
    case $f in
      "~/"*) printf '%s\n' "$HOME/${f#??}" ;;
      /*) printf '%s\n' "$f" ;;
      *) printf '%s\n' "$HOME/$f" ;;
    esac
  done
  for f in .zshenv .zprofile .zshrc .profile .bash_profile .bash_login; do printf '%s\n' "$HOME/$f"; done
}

# save <folder> <list>: copies the listed files, the links and the data folder there.
save() {
  mkdir -p "$1/files" "$1/links"
  sort -u "$2" > "$1/list"
  while IFS= read -r f; do
    [ -f "$f" ] || continue
    mkdir -p "$1/files$(dirname "$f")"
    cp -pL "$f" "$1/files$f"
  done < "$1/list"
  for l in gh glab hanko; do
    [ ! -L "$HOME/.local/bin/$l" ] || cp -P "$HOME/.local/bin/$l" "$1/links/$l"
  done
  # Without the socket and the locks of a running hanko.
  [ ! -d "$data" ] || (mkdir "$1/data" && cd "$data" && tar -cf - --exclude ./app.sock --exclude ./app.lock --exclude ./.lock .) | tar -xpf - -C "$1/data"
}

real() {
  default_data
  window_closed
  if [ -d "$backup" ]; then
    echo "Keeping the backup of $(cat "$backup/date")"
  else
    [ -d "$data" ] || fail "hanko is not set up here, so there is nothing to try it with. Use scripts/try.sh"
    rm -rf "$store/new"
    mkdir -p "$store/new"
    files > "$store/new/paths"
    save "$store/new" "$store/new/paths"
    date '+%Y-%m-%d %H:%M:%S' > "$store/new/date"
    # Only a complete backup gets its name.
    mv "$store/new" "$backup"
    echo "Backup: $backup"
  fi
  echo "From now on, \`hanko\` in the terminal can be this test version too. Go back with: scripts/try.sh --restore"
  HANKO_NO_UPDATE_CHECK=1 "$new" "$@"
}

# Whether hanko wrote the whole file: an identity file, or a shell file with nothing but its block.
only_hanko() {
  head -1 "$1" | grep -q '^# Managed by hanko' && return
  grep -q '^# >>> hanko' "$1" && ! sed '/^# >>> hanko/,/^# <<< hanko/d' "$1" | grep -q '[^[:space:]]'
}

restore() {
  default_data
  [ -d "$backup" ] || fail "There is no backup."
  window_closed
  # The state now is saved first, so that nothing done since is lost.
  after="$store/$(date +%Y%m%d-%H%M%S)"
  mkdir -p "$after/after"
  { cat "$backup/list"; files; } > "$after/paths"
  save "$after/after" "$after/paths"

  echo "Back to $(cat "$backup/date"). This will change:"
  while IFS= read -r f; do
    if [ -f "$backup/files$f" ]; then
      cmp -s "$backup/files$f" "$f" || echo "  put back  $f"
    # New since then: only what hanko itself wrote goes away.
    elif [ -f "$f" ] && only_hanko "$f"; then
      echo "  remove    $f"
    elif [ -f "$f" ]; then
      echo "  keep      $f (new since the backup, please check it yourself)"
    fi
  done < "$after/after/list"
  echo "  put back  $data"
  echo "Also other changes you made to these files since then. The state now stays in $after"
  if [ "${1:-}" != --yes ]; then
    printf 'Continue? [y/N] '
    read -r answer || answer=
    case $answer in y | Y | yes) ;; *) rm -rf "$after"; fail "Canceled. Nothing was changed." ;; esac
  fi

  while IFS= read -r f; do
    if [ -f "$backup/files$f" ]; then
      # Through a symlink, as hanko does. Unchanged files are left alone.
      cmp -s "$backup/files$f" "$f" || { mkdir -p "$(dirname "$f")" && cp -p "$backup/files$f" "$f"; }
    elif [ -f "$f" ] && only_hanko "$f"; then
      rm "$f"
    fi
  done < "$after/after/list"
  rm -rf "$data.restoring"
  cp -Rp "$backup/data" "$data.restoring"
  rm -rf "$data"
  mv "$data.restoring" "$data"
  for l in gh glab hanko; do
    link="$HOME/.local/bin/$l"
    # Never a program of the user's own, only links into hanko's data folder.
    case $(readlink "$link" 2>/dev/null || true) in "$data/bin/$l") rm "$link" ;; esac
    if [ -L "$backup/links/$l" ] && [ ! -e "$link" ] && [ ! -L "$link" ]; then cp -P "$backup/links/$l" "$link"; fi
  done
  mv "$backup" "$after/before"
  echo "Done. Both states are in $after. Delete it when you no longer need it."
}

test_home() {
  home=$(mktemp -d "${TMPDIR:-/tmp}/hanko-try.XXXXXX")
  home=$(cd "$home" && pwd -P)
  trap 'rm -rf "$home"' EXIT
  trap 'exit 1' INT TERM
  /usr/bin/git init -q "$home/code/work/app"
  /usr/bin/git init -q "$home/code/My Projects/app"
  echo "Test home: $home (with repos in ~/code/work and ~/code/My Projects), deleted when hanko ends"
  echo "Better not sign in here: glab keeps its tokens per server, not per home."
  # A short data folder, or the path of its socket gets too long.
  (cd "$home" && env -u GH_CONFIG_DIR -u GLAB_CONFIG_DIR -u GIT_CONFIG_GLOBAL -u XDG_CONFIG_HOME -u ZDOTDIR \
    HOME="$home" HANKO_DATA_DIR="$home/data" HANKO_KEYCHAIN="$home/none.keychain-db" HANKO_NO_UPDATE_CHECK=1 "$new" "$@")
}

case ${1:-} in
  --restore) shift; restore "$@"; exit ;;
  --real) mode=real; shift ;;
  -h | --help) sed -n '2,/^set /p' "$0" | sed '$d; s/^# \{0,1\}//'; exit ;;
  *) mode=test_home ;;
esac
[ $# -gt 0 ] || set -- app --foreground
build
"$mode" "$@"
