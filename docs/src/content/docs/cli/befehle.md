---
title: Befehle
description: Alle hanko-Befehle mit Optionen.
sidebar:
  order: 1
---

Jeder Befehl versteht `--json` für maschinenlesbare Ausgabe und `--help` für die Hilfe. Wo ein `<ordner>` erwartet wird, geht der
Kurzname (`firma`) oder der Pfad.

```sh
hanko                                   # Überblick: alle Ordner mit Identität, SSH-Schlüssel, Anmeldung
hanko which                             # Welche Identität gilt im aktuellen Ordner?
hanko add ~/code/firma --email du@firma.de --new-key --gitlab git.firma.de
hanko login firma                       # Token für glab/gh dieses Ordners
hanko check firma                       # E-Mail, SSH und Anmeldung prüfen
hanko edit firma --email neu@firma.de   # ändern; ein aktiver Ordner bleibt aktiv
hanko rules                             # alle Regeln in ~/.gitconfig
hanko adopt ~/code/kunde                # eine eigene Regel übernehmen
hanko link firma ~/.mate/companions/x   # weiterer Ordner mit derselben Identität und Anmeldung
hanko global set --name "Max Muster" --email max@privat.de
hanko shell install                     # glab/gh pro Ordner im Terminal
hanko app                               # die App öffnen
```

## Überblick

### `hanko` / `hanko status`

Zeigt alle Ordner mit Identität, SSH-Schlüssel und Anmeldung.

| Option | |
|---|---|
| `--offline` | glab/gh nicht nach dem Anmeldestatus fragen (schneller) |

```txt
hanko  Git-Identität pro Ordner

  ● firma   ~/code/firma/
            Mara Lind <mara@firma.example>
            ● ~/.ssh/id_ed25519_firma
            ○ glab · git.firma.example

  Überall sonst: Mara Lind <mara@example.org>
```

### `hanko list` (`ls`)

Zeigt alle Ordner, die hanko verwaltet, als kurze Liste.

### `hanko which [pfad]`

Zeigt, welche Identität an einem Ort gilt, ohne Pfad im aktuellen Ordner. Du siehst auch, ob sie aus einem hanko-Ordner, einer eigenen
Regel, dem Repo selbst oder der Standard-Identität kommt. In einem Repo antwortet Git selbst, sonst zählt die letzte passende Regel.

## Ordner verwalten

### `hanko add <ordner>`

Richtet einen Ordner ein und aktiviert ihn sofort.

| Option | |
|---|---|
| `--email <adresse>` | E-Mail in Commits (Pflicht) |
| `--name <name>` | Name in Commits. Standard: deine Standard-Identität |
| `--short <kurzname>` | Kurzname in hanko. Standard: Name des Ordners |
| `--ssh-key <pfad>` | Vorhandenen SSH-Schlüssel nutzen |
| `--new-key` | Neuen Schlüssel erzeugen: `~/.ssh/id_ed25519_<kurzname>` |
| `--gitlab [host]` | glab-Anmeldung für diesen Ordner. Standard: `gitlab.com` |
| `--github [host]` | gh-Anmeldung für diesen Ordner. Standard: `github.com` |
| `--no-activate` | Nur anlegen, die Regel noch nicht in `~/.gitconfig` schreiben |

Schlägt das Aktivieren fehl, entfernt hanko den Ordner wieder, damit du denselben Befehl erneut ausführen kannst. Ein neu erzeugter
Schlüssel bleibt und wird beim nächsten Versuch wiederverwendet.

### `hanko edit <ordner>`

Ändert einen Ordner. Ein aktiver Ordner bleibt aktiv, hanko schreibt Identitätsdatei und Regel neu. Schlägt das fehl, stellt hanko
`~/.gitconfig` und die Identitätsdateien wieder her.

| Option | |
|---|---|
| `--name`, `--email`, `--short` | wie bei `add` |
| `--dir <pfad>` | anderer Ordner |
| `--ssh-key <pfad>` / `--no-ssh-key` | anderer bzw. kein eigener Schlüssel mehr |
| `--gitlab [host]` / `--github [host]` / `--no-login` | Anmeldung ändern oder entfernen |

### `hanko activate <ordner>`

Aktiviert einen Ordner, den du mit `--no-activate` angelegt hast: hanko schreibt seine Regel in `~/.gitconfig`.

### `hanko remove <ordner>` (`rm`)

Entfernt einen Ordner aus hanko. Regel und Identitätsdatei verschwinden, und glab/gh wird für den Ordner abgemeldet. Deine Repos und
SSH-Schlüssel bleiben. Bei einem übernommenen Ordner kommt deine eigene Regel zurück.
`-y`/`--yes` fragt nicht nach.

### `hanko link [<ordner> <pfad>]`

Gibt einem weiteren Ordner dieselbe Identität und Anmeldung, egal wo er liegt. Ohne Angaben zeigt der Befehl alle mate-Companions
und ihren Ordner und ändert nichts. Eindeutige Companions ordnet hanko von selbst zu. Gehört
`<pfad>` schon zu einem anderen Ordner, wechselt er. Siehe [Worktrees und Companions](../../konzepte/worktrees-companions/).

### `hanko unlink <pfad>`

Hebt diese Zuordnung auf, auch eine automatische. Einen Companion ordnet hanko danach nicht mehr von selbst zu, auch wenn er noch keinen
Ordner hatte. Auf der Festplatte ändert sich nichts.

## Anmeldung und Schlüssel

### `hanko login <ordner>`

Meldet glab oder gh für genau diesen Ordner an. Du gibst das Token verdeckt ein. Bevor glab/gh es zu sehen bekommen, fragt hanko den
Server, wem es gehört ([Token-Prüfung](../../mehr/sicherheit/#token-prüfung)).

| Option | |
|---|---|
| `--token-stdin` | Token von stdin lesen, z. B. aus einem Passwortmanager |
| `--open` | vorher die Seite zum Erstellen eines Tokens öffnen |

```sh
op read "op://Firma/GitLab/token" | hanko login firma --token-stdin
```

### `hanko logout <ordner>`

Meldet glab oder gh für diesen Ordner ab. Ein Schlüsselbund-Eintrag wird nur gelöscht, wenn keine andere Konfiguration ihn nutzt.

### `hanko key <ordner>`

Zeigt den Public Key des Ordners. `--generate` erzeugt den Schlüssel am eingetragenen Pfad, `--copy` kopiert den Public Key in die Zwischenablage.

### `hanko check <ordner>` (`doctor`)

Prüft, ob in dem Ordner alles funktioniert. Dafür fragt hanko die Programme selbst:

- `git config user.email` im Ordner bzw. im ersten Repo darin
- `ssh -T git@<host>` mit dem Schlüssel des Ordners (`BatchMode`, `StrictHostKeyChecking=yes`)
- `glab auth status` bzw. `gh auth status`

## Bestehende Konfiguration

### `hanko rules`

Zeigt alle `includeIf`-Regeln in `~/.gitconfig`, auch deine eigenen.

```txt
~/.gitconfig
  hanko  gitdir:~/code/firma/ → ~/.gitconfig-firma
        Mara Lind · mara@firma.example
```

### `hanko adopt <ordner|bedingung>`

Übernimmt eine Regel, die du selbst eingerichtet hast. Siehe [Bestehende Regeln](../../konzepte/bestehende-regeln/).

### `hanko global`

Zeigt die Standard-Identität und globale glab/gh-Anmeldungen.

- `hanko global set --name <name> --email <adresse>`: setzt die Standard-Identität (`[user]` in `~/.gitconfig`), mit Sicherung.
- `hanko global logout <gitlab|github> <host>`: entfernt eine globale Anmeldung.

## Einrichten, öffnen, entfernen

### `hanko shell [status|install|remove]`

Sorgt dafür, dass glab und gh im Terminal pro Ordner angemeldet sind. `install` legt dafür Startskripte und Links in `~/.local/bin` an.
`status` prüft in echten Shells, ob sie gefunden werden. `install --shell-files` schreibt zusätzlich eine `PATH`-Zeile in die Startdateien von zsh und bash. Siehe [glab und gh pro Ordner](../../konzepte/glab-gh/).

### `hanko uninstall`

Macht alles rückgängig, was hanko geändert hat. SSH-Schlüssel und Sicherungen bleiben. Vorher zeigt der Befehl, was passiert,
und fragt nach. `-y` überspringt die Frage. Siehe [hanko entfernen](../../mehr/entfernen/).

### `hanko app`

Öffnet die [App](../../app/oberflaeche/) in einem eigenen Fenster. Das Terminal ist sofort wieder frei, und das Fenster bleibt offen,
auch wenn du das Terminal schließt. Ist die App schon offen, kommt sie nach vorn. Startet sie nicht, zeigt `--foreground` den Grund.

| Option | |
|---|---|
| `--foreground` | Im Terminal laufen lassen, bis du das Fenster schließt, und Fehlermeldungen zeigen |
