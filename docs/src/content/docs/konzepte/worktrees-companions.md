---
title: Worktrees und Companions
description: Identität und Anmeldung für Repos, die nicht im Ordner liegen.
sidebar:
  order: 5
---

## Git-Worktrees

Ein Worktree darf überall liegen. Es gilt immer der **Ordner des Haupt-Repos**, ohne dass du etwas einrichtest:

```sh
cd ~/code/firma/shop
git worktree add ~/worktrees/shop-fix
cd ~/worktrees/shop-fix
hanko which    # aus hanko-Ordner „firma“
gh pr list     # mit der Anmeldung von „firma“
```

Git vergleicht seine `gitdir:`-Regeln mit dem Git-Ordner, und der liegt bei einem Worktree im Haupt-Repo. Die Startskripte für glab und gh
richten sich genauso danach. Das gilt auch, wenn der Worktree in einem anderen hanko-Ordner liegt.
Gehört das Haupt-Repo zu keinem Ordner, nehmen glab und gh die Anmeldung des Ordners, in dem der Worktree liegt.

:::note
Hast du die Startskripte mit einer älteren Version eingerichtet, führe einmal `hanko shell install` aus oder öffne `hanko app`.
:::

## mate-Companions

Dieser Abschnitt betrifft dich nur, wenn du mate nutzt. Ein mate-Companion ist ein eigenes Git-Repo, meist unter `~/.mate/companions/`, also außerhalb deiner Ordner. hanko ordnet ihn
**automatisch** zu, sobald klar ist, wohin er gehört. Identität, SSH-Schlüssel und glab/gh-Anmeldung kommen dann von diesem Ordner,
auch in Worktrees des Companions.

- Es zählt der **Git-Server**: Der Companion gehört zu dem Ordner, dessen Repos überwiegend auf demselben Server liegen (`origin`).
- Passt **genau ein** aktiver Ordner, ordnet hanko zu. Passen mehrere, etwa zwei Ordner mit GitHub-Repos, entscheidest du:
  `hanko link` zeigt den passenden Befehl. Ordner, die noch nicht aktiv sind, zählen dabei nicht mit.
- hanko nimmt nur Companions aus mates eigener Liste (`~/.mate/config.yaml`). Der Link `.mate/companion` in einem Repo kann aus einem fremden
  Repo stammen und beeinflusst deshalb nur den Vorschlag.
- Hast du eine eigene Regel für den Companion, bleibt sie, auch wenn sie nur den SSH-Schlüssel setzt oder in `~/.config/git/config` steht.
- Kommt ein aktiver Ordner dazu oder fällt einer weg, prüft hanko seine eigenen Zuordnungen neu. Passt ein Companion dann zu mehreren Ordnern, nutzt er
  wieder deine Standard-Identität, und hanko sagt Bescheid. Was du selbst mit `hanko link` zugeordnet hast, bleibt.

Das geschieht beim Start von `hanko app`, bei `hanko` (Überblick, ohne `--json`) und nach dem Einrichten oder Ändern eines Ordners. Einen neuen
Companion kennt hanko also erst nach einem dieser Schritte.

```sh
hanko link                                          # alle Companions und ihr Ordner
hanko link firma ~/.mate/companions/shop-companion  # selbst zuordnen
hanko unlink ~/.mate/companions/shop-companion      # herausnehmen; hanko ordnet ihn dann nicht wieder zu
```

`hanko link <ordner> <pfad>` geht mit jedem Ordner, nicht nur mit Companions. Repos sucht hanko in deinen Ordnern bis zu drei Ebenen tief.
