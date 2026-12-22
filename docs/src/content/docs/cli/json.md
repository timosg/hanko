---
title: Skripte und JSON
description: hanko aus Skripten und anderen Programmen nutzen.
sidebar:
  order: 2
---

Jeder Befehl gibt mit `--json` maschinenlesbare Ausgabe aus. Das eignet sich für Shell-Prompts, Skripte oder Editor-Integrationen.

```sh
hanko which --json
```

```json
{
  "email": "mara@firma.example",
  "folder": "firma",
  "inactive": null,
  "name": "Mara Lind",
  "source": "folder",
  "sshKey": null
}
```

```sh
hanko list --json | jq -r '.[] | "\(.name)\t\(.directory)\t\(.gitUserEmail)"'
hanko status --offline --json | jq '.folders[].folder.name, .global.email'
```

`source` ist `folder` (hanko-Ordner), `handmade` (eigene Regel), `repo` (im Repo selbst eingestellt) oder `global`.

`hanko status --json` liefert `folders` (jeweils `folder` und `auth`), `global` (die Standard-Identität), `handmade` (von Hand
eingerichtete Regeln) und `shell` (Stand der glab/gh-Startskripte).

## Beispiel: Identität im Prompt

```sh
# ~/.zshrc
hanko_prompt() { hanko which --json 2>/dev/null | jq -r '.email // empty'; }
RPROMPT='%F{208}$(hanko_prompt)%f'
```

## Gefahrlos ausprobieren

hanko richtet sich nach `HOME` und, falls gesetzt, `HANKO_DATA_DIR`. So probierst du alles aus, ohne deine echte Konfiguration anzufassen:

```sh
export HOME=$(mktemp -d) HANKO_DATA_DIR=/tmp/hanko-test
hanko global set --name "Test" --email test@example.org
hanko add ~/code/x --email a@b.de --name A
cat ~/.gitconfig
```
