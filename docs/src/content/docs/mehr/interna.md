---
title: Interna
description: Was hanko im Detail schreibt, aufruft und speichert.
sidebar:
  order: 4
---

Für alle, die am Code arbeiten oder genau wissen wollen, was passiert. Zum Benutzen brauchst du nichts davon.

Im Code heißt ein eingerichteter Ordner `Profile`. Daher kommen Namen wie `profiles.json` und `<profil-id>`.

## Dateien und Aufgaben

| Datei | Inhalt |
|---|---|
| `crates/hanko-core/src/hanko.rs` | `Hanko`: jede Operation von CLI und App (Ordner speichern, aktivieren, entfernen, übernehmen, anmelden, prüfen, Startskripte, Deinstallation). Schreibzugriffe laufen unter einer Sperre auf `<Datenordner>/.lock`, damit App und CLI nie gleichzeitig schreiben. |
| `crates/hanko-cli/src/lib.rs` | Der Befehl `hanko` (clap): Ausgabe als Text oder `--json` |
| `src-tauri/src/main.rs` | Das ausgelieferte `hanko`: die CLI, mit dem Fenster hinter `hanko app` |
| `scripts/` | `package.sh` baut und packt ein Release, `licenses.ts` sammelt dafür die Lizenzen der eingebauten Pakete, `formula.sh` schreibt die Homebrew-Formula |
| `src-tauri/src/lib.rs` | Tauri-Commands, jeweils ein Aufruf in `Hanko` (`list_profiles`, `save_profile`, `delete_profile`, `apply_git_config`, `auth_status`, `auth_login`, `auth_logout`, `run_checks`, `git_overview`, `adopt_rule`, `set_global_identity`, `global_logins`, `global_logout`, `wrapper_*`, `uninstall_*`, dazu `list_ssh_keys`, `generate_ssh_key`, `copy_public_key`, `open_token_page`). Bei den `auth_*`-Commands wählt der Parameter `forge` zwischen `gitlab` und `github`. |
| `crates/hanko-core/src/forge.rs` | Gemeinsames Modell (`Forge`, `AuthStatus`, …), Dispatch, Token-Handling |
| `crates/hanko-core/src/gh.rs` | gh status (JSON)/login/logout/switch |
| `crates/hanko-core/src/profiles.rs` | Datenmodell, Validierung, `profiles.json` |
| `crates/hanko-core/src/gitconfig.rs` | Identitätsdatei und markierter Block, Übernehmen nativer Regeln, Standard-Identität, Sicherungen |
| `crates/hanko-core/src/native.rs` | Liest `~/.gitconfig`: Regeln innerhalb und außerhalb des Blocks, Identitäten der eingebundenen Dateien |
| `crates/hanko-core/src/glab.rs` | glab status/login/logout |
| `crates/hanko-core/src/ssh.rs` | Keys auflisten, erzeugen, Public Key kopieren (`pbcopy`) |
| `crates/hanko-core/src/checks.rs` | `hanko check` |
| `crates/hanko-core/src/paths.rs` | `~`-Expansion, Binary-Auflösung (`/opt/homebrew/bin`, …) |
| `src/` | React-UI: shadcn/ui (Base UI, Preset Nova), Tailwind v4, Geist/Geist Mono, motion für Animationen |
| `src/App.tsx` | Gerüst: feste Kopfzeile, Hauptbildschirm, Sheets |
| `src/NewFolder.tsx` | Geführtes Einrichten eines neuen Ordners mit Fortschritt je Schritt |
| `src/FoundDetail.tsx` | Selbst eingerichteter Ordner im Sheet: Ist-Zustand und *Bearbeiten* (übernimmt die Regel) |
| `src/ProfileDetail.tsx` | Ein Ordner im Sheet: Status mit Aktionen (Aktivieren, Schlüssel erzeugen, Anmelden, Prüfen), Einstellungen, Details |
| `src/pages/` | Ordner (Hauptbildschirm) und Technische Details (`~/.gitconfig`-Regeln) |
| `src/components/wrapper-setup.tsx` | glab/gh-Startskripte einrichten und entfernen |
| `crates/hanko-core/src/instance.rs` | Nur ein Fenster pro Datenordner: Sperre `app.lock`, ein zweiter Start holt es über `app.sock` nach vorn |
| `crates/hanko-core/src/uninstall.rs` | „hanko vollständig entfernen“: Vorschau und Rückbau |
| `crates/hanko-core/src/companions.rs` | `hanko link`/`unlink` und die automatische Zuordnung von mate-Companions |
| `crates/hanko-core/src/cliscope.rs` | glab/gh pro Ordner: Config-Ordner, `folders.tsv`, Startskripte, Links in `~/.local/bin` |
| `src/components/token-form.tsx` | Token-Eingabe: der Wert bleibt nur im Eingabefeld und wird beim Absenden sofort geleert |
| `src/dev-mock.ts` | Testdaten für die Browser-Vorschau (nicht im Produktions-Bundle) |

## Datenmodell

Die Ordner stehen in `~/Library/Application Support/io.github.timosg.hanko/profiles.json`, ohne Tokens oder andere Geheimnisse.

```ts
type Profile = {
  id: string; name: string; directory: string;
  gitUserName: string; gitUserEmail: string;
  sshKeyPath?: string;
  forge?: "gitlab" | "github";
  forgeHost?: string;   // bei GitHub ohne Angabe: github.com
  configFile?: string;  // übernommene Datei; sonst ~/.gitconfig-<name>
  linked?: string[];    // weitere Ordner, über `hanko link` oder automatisch (mate-Companions)
};
```
Profile im alten Format mit `gitlabHost` werden beim Laden automatisch übernommen (`forge: "gitlab"`).

hanko hieß früher git-identity-manager. Die Markierung `# >>> git-identity-manager >>>` und die Kopfzeile
`# Managed by git-identity-manager` erkennt es weiterhin und ersetzt sie beim nächsten Schreiben. Von selbst schreibt es dafür nichts.

## Schreiben in ~/.gitconfig

Die Grundregeln stehen unter [Was in ~/.gitconfig steht](../../konzepte/gitconfig/) und
[Bestehende Regeln übernehmen](../../konzepte/bestehende-regeln/). Dazu kommt:

- Speicherst du einen aktiven Ordner, schreibt hanko Identitätsdatei und Block neu. Entfernst du ihn, verschwindet beides.
- Jeder [zusätzlich zugeordnete Ordner](../../konzepte/worktrees-companions/) bekommt eine eigene Regel im Block, mit derselben
  Identitätsdatei. Welche Zuordnungen von hanko selbst stammen, steht in `companions.json`. Nur die prüft es neu, wenn sich die aktiven
  Ordner ändern.

## Was `hanko check` prüft

Als Test-Repo dient der Ordner selbst oder sein erstes Unterverzeichnis mit `.git`, Haupt-Repos vor Worktrees. Dort laufen:

- `git config user.email`
- `ssh -T git@<host>` mit dem Schlüssel des Ordners (`BatchMode`, `StrictHostKeyChecking=yes`)
- `glab auth status` oder `gh auth status`

## glab (geprüft mit 1.135)

- hanko ruft `glab auth login --hostname <host> --git-protocol ssh --stdin` auf. Den Schlüsselbund nutzt glab von sich aus, eine Option
  `--use-keyring` gibt es nicht. Klartext gäbe es nur mit `--insecure-storage`.
- Bei einem ungültigen Token beendet sich glab mit Exit 0 und speichert es trotzdem. Deshalb
  [prüft hanko jedes Token vorher](../sicherheit/#token-prüfung). Nach dem Anmelden stellt es außerdem sicher, dass das Token nicht im
  Klartext in der glab-Konfiguration steht.
- Beim ersten Anmelden macht glab diesen Server zum Standard, solange für gitlab.com nichts hinterlegt ist.

## gh (geprüft mit 2.107)

- gh speichert Tokens im Schlüsselbund pro Server und Konto, dazu das Token des aktiven Kontos noch einmal pro Server. Diesen zweiten
  Eintrag lesen alle Konfigurationen, deshalb nutzt hanko ihn für Ordner nicht.
- Stattdessen hat jeder GitHub-Ordner einen eigenen Eintrag (Dienst `hanko-gh`, Konto = Profil-ID), geschrieben über `security -i`.
  Startskript und App geben ihn als `GH_TOKEN` weiter, bei GitHub Enterprise Server als `GH_ENTERPRISE_TOKEN` mit `GH_HOST`.
- `gh auth login` nutzten nur ältere Versionen. Deren Anmeldungen räumt hanko auf, wenn du den Ordner neu anmeldest.
- Classic Tokens brauchen `repo` und `read:org`.
- Den Status liest hanko als JSON: `gh auth status --hostname <host> --json hosts`.
- Variablen wie `GH_TOKEN` und `GITLAB_TOKEN` aus deiner Umgebung entfernt hanko für seine eigenen Aufrufe. Sie würden den Status verfälschen.

## Startskripte und Anmeldungen

- Ein Config-Ordner entsteht erst beim Anmelden. Ordner ohne Anmeldung fragt hanko gar nicht erst bei glab oder gh ab.
- Außerhalb deiner Ordner zeigen die Startskripte auf den leeren Config-Ordner `cli/none`.
- In Worktrees finden sie das Haupt-Repo über `git rev-parse --absolute-git-dir`. Liegt es in keinem Ordner, zählt der aktuelle Pfad.
- Nach dem Einrichten startet hanko `zsh -lic`, `zsh -lc` und `bash -lc` und meldet, wo zuerst ein anderes `gh` kommt.
- Beim Abmelden löscht hanko einen Schlüsselbund-Eintrag nur, wenn keine andere Konfiguration ihn nutzt. Sonst vergisst nur diese eine
  Konfiguration den Server. Das entscheidet `cliscope::release`.
- Lässt sich eine Anmeldung beim Entfernen oder Umstellen eines Ordners nicht löschen, zeigt hanko eine Warnung.

## Die App

- Die Webview darf nur hankos eigene Commands aufrufen und das Fenster verschieben (`core:window:allow-start-dragging`). Festgelegt ist das
  in `build.rs` (`AppManifest::commands`) und `capabilities/default.json`.
- Die Content-Security-Policy erlaubt bei `style-src` auch `'unsafe-inline'`, weil sonner, motion und Base UI zur Laufzeit
  `<style>`-Elemente einfügen. Die App lädt keine fremden Inhalte, und React maskiert alle Werte.
