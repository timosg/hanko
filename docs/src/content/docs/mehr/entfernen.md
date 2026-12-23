---
title: hanko entfernen
description: Alles rückgängig machen, was hanko geändert hat.
sidebar:
  order: 2
---

```sh
hanko uninstall
```

In der App findest du das unter *Technische Details* → **hanko vollständig entfernen**. Beide Wege zeigen dir zuerst, was passiert.

Schließe die App, bevor du den Befehl ausführst. Ist sie noch offen, bricht er ab, ohne etwas zu ändern.

## Was passiert

1. **Übernommene Ordner** bekommen deine ursprüngliche Regel zurück.
2. Der **hanko-Block** in `~/.gitconfig` und hankos Dateien `~/.gitconfig-<kurzname>` verschwinden, in einem Schreibvorgang mit Sicherung.
   Schlägt er fehl, passiert nichts weiter.
3. hanko meldet **glab und gh** in allen Ordnern ab.
4. Die Links in `~/.local/bin`, die Startskripte und hankos Blöcke in Shell-Dateien werden entfernt.
5. Zuletzt wird `~/Library/Application Support/io.github.timosg.hanko/` gelöscht.

Den Datenordner löscht hanko nur, wenn er nachweislich hanko gehört: kein Symlink, nicht `$HOME` oder darüber, und nur hankos eigene
Einträge (`profiles.json`, `folders.tsv`, `companions.json`, `known_hosts`, `.lock`, `app.lock`, `app.sock`, `bin/`, `cli/`). Sonst bricht hanko ab, bevor sich etwas ändert,
etwa bei einem falsch gesetzten `HANKO_DATA_DIR`.

## Was bleibt

- **SSH-Schlüssel**: Sie sind vielleicht schon bei GitLab oder GitHub eingetragen.
- **Alle Sicherungen** (`~/.gitconfig.bak-…`, `~/.zshrc.bak-…`).

Lösche danach das Programm selbst, je nachdem, wie du es installiert hast:

```sh
brew uninstall hanko              # Homebrew
rm ~/.local/bin/hanko             # aus dem Quellcode
cargo uninstall hanko-cli         # nur CLI, mit cargo
```
