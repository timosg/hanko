---
title: Sicherheit
description: Wie hanko mit Tokens, Eingaben und Dateien umgeht.
sidebar:
  order: 1
---

## Der Weg eines Tokens

1. **Eingabe**: Passwortfeld oder verdeckte Eingabe im Terminal. Das Feld wird beim Absenden geleert.
2. **Prüfung**: curl fragt den Server, wem das Token gehört. Das Token geht über **stdin**.
3. **Speichern** im **macOS-Schlüsselbund**, ebenfalls über stdin: bei GitLab durch glab, bei GitHub durch hanko (`security -i`).

Das Token steht nie in einem Programmargument, in einer Datei oder im Log, und hanko überschreibt den Puffer danach mit Nullen.

An gh geht das Token des Ordners als Umgebungsvariable `GH_TOKEN`, wie gh es vorsieht. Diese Umgebung können nur du selbst und root
lesen, und beide kommen ohnehin an den Schlüsselbund.

## Token-Prüfung

Bevor glab/gh etwas speichern und bevor hanko eine Anmeldung ändert, fragt es den Server:

| | Endpunkt |
|---|---|
| GitLab | `https://<host>/api/v4/user` |
| GitHub | `https://api.github.com/user` bzw. `https://<host>/api/v3/user` |

curl läuft dabei nur über HTTPS, ohne Weiterleitungen und ohne deine `.curlrc`. Lehnt der Server ab (401, 403, fehlende Rechte), ist
nichts verändert, auch die globale Anmeldung nicht. Bei GitHub-Classic-Tokens prüft hanko zusätzlich die Scopes `repo` und `read:org`.

:::note[Warum vorher prüfen?]
glab 1.135 beendet sich bei einem ungültigen Token mit Exit 0 und speichert es trotzdem. Ein abgelehntes Token erreicht glab deshalb gar nicht erst.
:::

## Eingaben

hanko prüft alle Eingaben. Pfade dürfen keine Steuerzeichen, Anführungszeichen oder Leerzeichen enthalten, Hostnamen nur `[a-z0-9.-]`
ohne führendes `-`. So kann niemand Einträge in die gitconfig oder zusätzliche Programmargumente einschleusen.

## SSH

`hanko check` vertraut keinem Server beim ersten Kontakt (`StrictHostKeyChecking=yes`) und schreibt nichts in `~/.ssh/known_hosts`.
Für github.com und gitlab.com bringt hanko die veröffentlichten Host-Keys mit.

## Die App

- Das Frontend hat **keinen Shell-, Dateisystem- oder Opener-Zugriff**. Die Tauri-Capability erlaubt nur hankos eigene Commands und das
  Verschieben des Fensters.
- Eine strikte **Content-Security-Policy**: nur eigene Skripte, Styles, Fonts und Bilder, IPC als einzige Verbindung; `object-src`,
  `base-uri`, `form-action` und `frame-ancestors` auf `'none'`.
- Die App lädt keine fremden Inhalte.

## Dateien

- Schreibvorgänge sind atomar und laufen unter einer Sperre, damit App und CLI nie gleichzeitig schreiben.
- Vor jeder Änderung an `~/.gitconfig`, einer übernommenen Identitätsdatei oder einer Shell-Datei legt hanko eine Sicherung an.
- In `profiles.json` stehen keine Tokens oder andere Geheimnisse.
