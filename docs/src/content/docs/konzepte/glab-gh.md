---
title: glab und gh pro Ordner
description: Die GitLab- und GitHub-CLI sind nur dort angemeldet, wo sie hingehören.
sidebar:
  order: 3
---

Normalerweise gilt eine Anmeldung bei `glab` oder `gh` überall. hanko meldet beide pro Ordner an.
**Außerhalb deiner Ordner gibt es keine Anmeldung.**

## So funktioniert es

1. Jeder Ordner hat eigene Config-Ordner unter
   `~/Library/Application Support/io.github.timosg.hanko/cli/<profil-id>/{gh,glab}` (`GH_CONFIG_DIR` bzw. `GLAB_CONFIG_DIR`).
   Darin stehen **keine Tokens**. Die liegen im macOS-Schlüsselbund.
2. Startskripte `…/io.github.timosg.hanko/bin/{gh,glab}` suchen den aktuellen Ordner (`pwd -P`) in `folders.tsv`, den innersten zuerst,
   setzen den passenden Config-Ordner und starten das echte Programm. `gh` bekommt dazu das Token des Ordners (siehe unten).
   In einem [Worktree](../worktrees-companions/) zählt der Ordner des Haupt-Repos.
3. Außerhalb deiner Ordner zeigen sie auf einen leeren Config-Ordner. Dort gibt es keine Anmeldung, und `auth login` lehnen sie ab.
   Dasselbe gilt für `gh auth token` und `gh auth git-credential`, sonst gäbe gh das Token einer noch vorhandenen globalen Anmeldung heraus.
4. Links in `~/.local/bin` (`gh`, `glab`, `hanko`) bringen die Skripte in den `PATH`. Deine Shell-Dateien bleiben unverändert, und
   fremde Dateien dort überschreibt hanko nie.

hanko legt die Links erst an, wenn du `hanko shell install` ausführst oder in der App auf **Einrichten** klickst. `hanko shell remove` löscht sie wieder.

### Wenn zuerst ein anderes gh kommt

`~/.local/bin` muss im `PATH` vor Homebrew stehen. hanko prüft das in echten Shells, auch so, wie Skripte und Coding-Agenten sie
starten (`zsh -lc`, `bash -lc`), und nennt die Shells, in denen es nicht stimmt. Dann stellst du den Ordner selbst nach vorn, oder hanko
schreibt einen markierten Block in `~/.zshenv`, `~/.zprofile`, `~/.zshrc` und `~/.profile` (und in `~/.bash_profile` oder `~/.bash_login`, falls vorhanden):

```sh
hanko shell install --shell-files
```

Vorher legt hanko `<datei>.bak-<zeitstempel>` an. Den Block früherer Versionen in `~/.zshrc` entfernt `hanko shell install`, sobald die Links reichen.

Ein Aufruf über den vollen Pfad (`/opt/homebrew/bin/gh`) umgeht hanko immer.

## Anmelden

```sh
hanko login firma
```

1. hanko fragt den Server, wem das Token gehört. Lehnt er ab, ändert sich nichts.
2. Das Token landet im Schlüsselbund: bei GitLab über glab, bei GitHub in einem eigenen Eintrag des Ordners.
3. Eine **globale** Anmeldung für denselben Server entfernt hanko, sonst würde sie überall gelten.

## GitHub: mehrere Organisationen

Fine-grained Tokens und SSO-Freigaben gelten pro Organisation. Bei GitHub hat deshalb **jeder Ordner sein eigenes Token**, auch
innerhalb eines Kontos. Lege pro Organisation einen Unterordner an. Der innere Ordner gewinnt:

```sh
hanko add ~/code/github/org-a --email du@org-a.de --github
hanko login org-a

hanko add ~/code/github/org-b --email du@org-b.de --github
hanko login org-b
```

```text
~/code/github/         →  dein privates Token
~/code/github/org-a/   →  Token für Organisation A
~/code/github/org-b/   →  Token für Organisation B
```

Das Startskript reicht das Token als `GH_TOKEN` an gh weiter (bei GitHub Enterprise Server als `GH_ENTERPRISE_TOKEN`).
`gh auth status` zeigt deshalb „(GH_TOKEN)“ als Quelle.

:::caution[GitHub Enterprise Server]
gh schickt `GH_ENTERPRISE_TOKEN` an jeden Server außerhalb der GitHub-Cloud. Das Startskript bricht deshalb ab, wenn ein Argument
oder `GH_REPO` einen anderen Server nennt, etwa `gh pr view https://fremd.example/…`. Links in Texten
(etwa `--body`, `--title`, `--notes`, auch als `-b`, `-t`, `-n`) sind erlaubt. Fragt git über `gh auth git-credential` nach dem Passwort
für einen fremden Server, bekommt es keine Antwort. Server, die in gh-Aliasen oder -Erweiterungen stecken, erkennt es nicht.
:::

## GitLab: geteilte Schlüsselbund-Einträge

glab speichert ein Token pro Server, nicht pro Ordner. Abmelden löscht es deshalb erst, wenn kein anderer Ordner es nutzt.

:::caution[Grenze bei GitLab]
Alle Ordner auf **demselben GitLab-Server** teilen sich ein Konto. Ein Token für ein anderes Konto lehnt hanko ab, statt den
anderen Ordner still umzustellen.
:::

Wer glab/gh über den vollen Pfad aufruft, umgeht die Startskripte und bekommt die globale Anmeldung, falls es noch eine gibt.
`hanko global` zeigt sie, `hanko global logout` entfernt sie.
