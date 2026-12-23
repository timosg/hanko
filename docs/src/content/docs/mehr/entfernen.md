---
title: hanko entfernen
description: Alles rückgängig machen, was hanko geändert hat.
sidebar:
  order: 2
---

```sh
hanko uninstall
```

Oder in der App unter *Technische Details* → **hanko vollständig entfernen**. Beide zeigen zuerst genau an, was passiert.
Ist das Fenster von `hanko app` noch offen, bricht der Befehl ab, ohne etwas zu ändern: erst das Fenster schließen.

## Was passiert

1. **Selbst eingerichtete Ordner** bekommen ihre ursprüngliche Regel zurück.
2. Der **hanko-Block** in `~/.gitconfig` und die eigenen `~/.gitconfig-<name>` verschwinden, in einem Schreibvorgang mit Sicherung.
   Schlägt er fehl, passiert nichts weiter.
3. Die **glab/gh-Anmeldungen** der Ordner werden abgemeldet.
4. Die Links in `~/.local/bin`, die Startskripte und hankos Blöcke in Shell-Dateien werden entfernt.
5. Zuletzt wird `~/Library/Application Support/io.github.timosg.hanko/` gelöscht.

Den Datenordner löscht hanko nur, wenn er nachweislich hanko gehört: kein Symlink, nicht `$HOME` oder darüber, und nur hankos eigene
Einträge (`profiles.json`, `folders.tsv`, `companions.json`, `known_hosts`, `.lock`, `app.lock`, `app.sock`, `bin/`, `cli/`). Sonst bricht der Rückbau ab, bevor sich etwas ändert,
etwa bei einem falsch gesetzten `HANKO_DATA_DIR`.

## Was bleibt

- **SSH-Schlüssel**: Sie sind vielleicht schon bei GitLab oder GitHub eingetragen.
- **Alle Sicherungen** (`~/.gitconfig.bak-…`, `~/.zshrc.bak-…`).

Danach das Programm selbst löschen, je nachdem, wie du es installiert hast:

```sh
brew uninstall hanko              # Homebrew
rm ~/.local/bin/hanko             # aus dem Quellcode
cargo uninstall hanko-cli         # nur CLI, mit cargo
```
