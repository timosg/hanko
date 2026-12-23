# hanko 判子

> **English:** hanko is a macOS command-line tool with a window (`hanko app`) that sets your Git identity, SSH key and `gh`/`glab` login per folder, so work and
> private repositories never mix. Tokens stay in the macOS keychain. The interface and the documentation are in German.

Ein Hanko ist der japanische Namensstempel, mit dem man Dokumente als „von mir“ kennzeichnet.
hanko tut das für Git: Es legt pro Ordner fest, mit welchem Namen, welcher E-Mail, welchem SSH-Key und
welchem GitLab/GitHub-Konto du arbeitest. hanko ist **ein Programm für das Terminal** (`hanko`), und `hanko app` öffnet
dazu eine **Oberfläche im eigenen Fenster** (Tauri v2 + React + TypeScript). Beide laufen auf demselben Rust-Kern und
denselben Daten: Was du im Terminal einrichtest, steht im Fenster, und umgekehrt.

- **Git-Identität** per `includeIf "gitdir:<ordner>/"` in `~/.gitconfig` → `~/.gitconfig-<profil>`
- **SSH-Key** pro Profil (`core.sshCommand = ssh -i <key> -o IdentitiesOnly=yes`)
- **CLI-Login nur pro Ordner**: GitLab über `glab`, GitHub über `gh` (Token im macOS-Schlüsselbund; bei GitHub ein eigenes pro Ordner, z. B. eines pro Organisation). Außerhalb der
  Ordner gibt es keine Anmeldung, siehe *glab/gh pro Ordner*.
- **Oberfläche:** ein Hauptbildschirm mit einer Zeile pro Ordner, links *Git* (Name, E-Mail, SSH-Schlüssel; gilt nur
  für den Ordner), rechts *CLI* (glab/gh-Anmeldung; gilt ebenfalls nur für den Ordner), mit Ampeln und „Anmelden“ direkt in der
  Zeile. Darunter „Alle anderen Ordner“: die Standard-Identität (`[user]` in `~/.gitconfig`, direkt dort änderbar) und
  übrige globale glab/gh-Anmeldungen (zum Entfernen). „Neuer Ordner“ führt
  in vier Schritten (Ordner, Identität, SSH-Schlüssel, glab/gh-Token) und erledigt dann alles mit einem Klick: Profil
  speichern, Schlüssel erzeugen, aktivieren, anmelden. Ein Ordner öffnet sich als Sheet mit Status, Einstellungen und
  eingeklappten technischen Details.
- **Bestehende Konfiguration:** Ordner-Regeln, die schon in `~/.gitconfig` stehen, erscheinen als normale Zeile
  („von dir eingerichtet“). Beim ersten *Bearbeiten* fragt die App einmal nach und übernimmt die Regel dann. Alle `include`/`includeIf`-Regeln und der Stand des glab/gh-Wrappers stehen im Sheet *Technische Details*.

## Dokumentation

Die Doku-Seite liegt in `docs/` (Astro + Starlight): `cd docs && bun install && bun run dev` → http://localhost:4321/hanko/.
Ein Push auf `main`, der `docs/` ändert, veröffentlicht sie über GitHub Pages (`.github/workflows/docs.yml`).
Dafür einmal im Repo unter *Settings → Pages → Source* „GitHub Actions“ wählen.

## Im Terminal

```sh
hanko                                   # Überblick: alle Ordner mit Identität, SSH-Schlüssel, Anmeldung
hanko which                             # Welche Identität gilt im aktuellen Ordner?
hanko add ~/code/firma --email du@firma.de --new-key --gitlab git.firma.de
hanko login firma                       # Token für glab/gh dieses Ordners (verdeckte Eingabe, oder --token-stdin)
hanko check firma                       # Commits, SSH und Anmeldung wirklich prüfen (alias: doctor)
hanko edit firma --email neu@firma.de   # ändern; ein aktiver Ordner bleibt aktiv
hanko rules                             # alle Regeln in ~/.gitconfig, auch die von Hand eingerichteten
hanko adopt ~/code/kunde                # eine von Hand eingerichtete Regel übernehmen
hanko link firma ~/.mate/companions/x   # weiterer Ordner mit derselben Identität und Anmeldung (ohne Angaben: Companions zeigen)
hanko global set --name "Max Muster" --email max@privat.de
hanko shell install                     # glab/gh pro Ordner im Terminal (und `hanko` im PATH)
hanko app                               # die Oberfläche in einem Fenster öffnen
hanko --help                            # alle Befehle; --json für maschinenlesbare Ausgabe
```

`hanko app` gibt das Terminal sofort wieder frei; das Fenster bleibt offen, auch wenn du das Terminal schließt. Ist schon
eines offen, kommt es nach vorn. Startet es nicht, zeigt `hanko app --foreground` den Grund.

## Installieren

hanko ist eine einzelne Datei ohne `.app` und ohne Installer.

**Mit Homebrew** (ab dem ersten Release, siehe *Veröffentlichen*):

```sh
brew install timosg/tap/hanko
```

**Aus dem Quellcode** (braucht [Rust](https://rustup.rs), [Bun](https://bun.sh) und die Xcode Command Line Tools):

```sh
bun install
bun run tauri build                     # → target/release/hanko
mkdir -p ~/.local/bin && install -m 755 target/release/hanko ~/.local/bin/hanko
```

`~/.local/bin` muss im `PATH` stehen. Nur die CLI, ohne Fenster und ohne Bun: `cargo install --path crates/hanko-cli`.

Danach bringt `hanko shell install` (oder „Einrichten“ im Fenster) die Anmeldung pro Ordner für `gh` und `glab` ins Terminal.

hanko ist nicht mit einer Developer-ID signiert. Bei Homebrew und beim eigenen Build stört das nicht. Lädst du das Archiv
dagegen mit dem Browser herunter, blockiert macOS den Start; prüfe zuerst mit
`gh attestation verify hanko-*.tar.gz --repo timosg/hanko`, dass es aus dem Release-Workflow dieses Repos stammt. Danach
gibt `xattr -d com.apple.quarantine hanko` die Datei frei.

## Veröffentlichen

Einmalig:

1. Das Repo `timosg/hanko` öffentlich machen: Homebrew lädt die Archive ohne Anmeldung.
2. Ein öffentliches Repo `timosg/homebrew-tap` anlegen, mit mindestens einem Commit (z. B. einer README).
3. Optional, damit die Formula von selbst dorthin kommt: Schlüsselpaar mit `ssh-keygen -t ed25519 -N "" -f tap_key` erzeugen,
   `tap_key.pub` im Tap-Repo als *Deploy key* mit Schreibrecht eintragen, in `timosg/hanko` unter
   *Settings → Environments* das Environment `homebrew-tap` anlegen, dich als *Required reviewer* eintragen, nur Tags `v*`
   zulassen und dort den Inhalt von `tap_key` als Secret `TAP_DEPLOY_KEY` speichern (nicht als Repo-Secret: das bekäme
   jeder Workflow ohne Freigabe). Ohne Secret `hanko.rb` aus dem Release von Hand nach `Formula/` im Tap kopieren.

Pro Version: `version` in `Cargo.toml`, `package.json` und `src-tauri/tauri.conf.json` erhöhen, committen, dann

```sh
git tag v0.1.0 && git push origin v0.1.0
```

`.github/workflows/release.yml` testet, prüft die Abhängigkeiten auf bekannte Lücken, baut für Apple Silicon und Intel und legt
das Release mit Archiven, Herkunftsnachweis und Formula an. Meldet das Audit eine Lücke, entsteht kein Release.

## Entwicklung

```sh
bun install
bun run app                     # Fenster aus dem Quellcode starten (mit Hot Reload)
bun run dev                     # UI-Vorschau im Browser mit Testdaten (mockIPC, nur dev)
bun run tauri build             # → target/release/hanko, CLI und Fenster in einer Datei
cargo run -p hanko-cli -- status  # CLI aus dem Quellcode
cargo test --workspace          # Rust-Tests (inkl. echtem git gegen temporäres HOME)
# Netzwerk- und Schlüsselbund-Tests, die ungültige Tokens abweisen (je ein eigener Prozess):
GIM_TEST_HOST=gitlab.com cargo test -p hanko-core glab::tests -- --ignored
cargo test -p hanko-core gh::tests -- --ignored
# CLI gefahrlos ausprobieren: eigenes HOME und eigener Datenordner
HOME=$(mktemp -d) HANKO_DATA_DIR=/tmp/hanko-test cargo run -p hanko-cli -- add ~/code/x --email a@b.de --name A
```

## Aufbau

Ein Cargo-Workspace mit drei Crates: `crates/hanko-core` (alles, was hanko tut, ohne Oberfläche),
`crates/hanko-cli` (der Befehl `hanko`) und `src-tauri` (das Fenster, dazu die CLI: das ausgelieferte Programm). Die Build-Ausgabe liegt in `target/` im Projektordner.

| Datei | Inhalt |
|---|---|
| `crates/hanko-core/src/hanko.rs` | `Hanko`: jede Operation von CLI und App (Ordner speichern, aktivieren, entfernen, übernehmen, anmelden, prüfen, Wrapper, Deinstallation). Schreibzugriffe laufen unter einer Sperre auf `<Datenordner>/.lock`, damit App und CLI nie gleichzeitig schreiben. |
| `crates/hanko-cli/src/lib.rs` | Der Befehl `hanko` (clap): Ausgabe als Text oder `--json` |
| `src-tauri/src/main.rs` | Das ausgelieferte `hanko`: die CLI, mit dem Fenster hinter `hanko app` |
| `scripts/` | `package.sh` baut und packt ein Release, `licenses.ts` sammelt dafür die Lizenzen der eingebauten Pakete, `formula.sh` schreibt die Homebrew-Formula |
| `src-tauri/src/lib.rs` | Tauri-Commands, jeweils ein Aufruf in `Hanko` (`list_profiles`, `save_profile`, `delete_profile`, `apply_git_config`, `auth_status`, `auth_login`, `auth_logout`, `run_checks`, `git_overview`, `adopt_rule`, `set_global_identity`, `global_logins`, `global_logout`, `wrapper_*`, `uninstall_*`, dazu `list_ssh_keys`, `generate_ssh_key`, `copy_public_key`, `open_token_page`). Bei den `auth_*`-Commands wählt der Parameter `forge` zwischen `gitlab` und `github`. |
| `crates/hanko-core/src/forge.rs` | Gemeinsames Modell (`Forge`, `AuthStatus`, …), Dispatch, Token-Handling |
| `crates/hanko-core/src/gh.rs` | gh status (JSON)/login/logout/switch |
| `crates/hanko-core/src/profiles.rs` | Datenmodell, Validierung, `profiles.json` |
| `crates/hanko-core/src/gitconfig.rs` | Identitätsdatei und markierter Block, Übernehmen nativer Regeln, Standard-Identität, Backups |
| `crates/hanko-core/src/native.rs` | Liest `~/.gitconfig`: Regeln innerhalb und außerhalb des Blocks, Identitäten der eingebundenen Dateien |
| `crates/hanko-core/src/glab.rs` | glab status/login/logout |
| `crates/hanko-core/src/ssh.rs` | Keys auflisten, erzeugen, Public Key kopieren (`pbcopy`) |
| `crates/hanko-core/src/checks.rs` | Ampel-Check |
| `crates/hanko-core/src/paths.rs` | `~`-Expansion, Binary-Auflösung (`/opt/homebrew/bin`, …) |
| `src/` | React-UI: shadcn/ui (Base UI, Preset Nova), Tailwind v4, Geist/Geist Mono, motion für Animationen |
| `src/App.tsx` | Gerüst: feste Kopfzeile, Hauptbildschirm, Sheets |
| `src/NewFolder.tsx` | Geführtes Einrichten eines neuen Ordners mit Fortschritt je Schritt |
| `src/FoundDetail.tsx` | Selbst eingerichteter Ordner im Sheet: Ist-Zustand und *Bearbeiten* (übernimmt die Regel) |
| `src/ProfileDetail.tsx` | Ein Ordner im Sheet: Status mit Aktionen (Aktivieren, Schlüssel erzeugen, Anmelden, Prüfen), Einstellungen, Details |
| `src/pages/` | Ordner (Hauptbildschirm) und Technische Details (`~/.gitconfig`-Regeln) |
| `src/components/wrapper-setup.tsx` | glab/gh-Wrapper einrichten und entfernen |
| `crates/hanko-core/src/instance.rs` | Nur ein Fenster pro Datenordner: Sperre `app.lock`, ein zweiter Start holt es über `app.sock` nach vorn |
| `crates/hanko-core/src/uninstall.rs` | „hanko vollständig entfernen“: Vorschau und Rückbau |
| `crates/hanko-core/src/companions.rs` | `hanko link`/`unlink` und die automatische Zuordnung von mate-Companions |
| `crates/hanko-core/src/cliscope.rs` | glab/gh pro Ordner: Config-Ordner, `folders.tsv`, Wrapper-Skripte, Links in `~/.local/bin` |
| `src/components/token-form.tsx` | Token-Eingabe: der Wert bleibt nur im Eingabefeld und wird beim Absenden sofort geleert |
| `src/dev-mock.ts` | Testdaten für die Browser-Vorschau (nicht im Produktions-Bundle) |

Profile liegen in `~/Library/Application Support/io.github.timosg.hanko/profiles.json`. Darin stehen keine Secrets.

Die App hieß früher git-identity-manager. Block-Markierungen
`# >>> git-identity-manager >>>` und Kopfzeilen `# Managed by git-identity-manager` erkennt hanko weiter; beim nächsten
Schreiben ersetzt es sie durch die neuen Namen. Von selbst schreibt hanko dafür nichts.

## Verhalten

- **Anwenden** schreibt `~/.gitconfig-<profil>` und baut den Block zwischen
  `# >>> hanko >>>` und `# <<< hanko <<<` in `~/.gitconfig` neu auf.
  Den Rest der Datei fasst die App nicht an. Vor jeder Änderung legt sie `~/.gitconfig.bak-<YYYYMMDD-HHMMSS>` an.
  Ohne Änderung schreibt sie nichts und legt kein Backup an. Fehlt der Block, hängt sie ihn ans Ende an, damit er Vorrang hat.
  Bei verschachtelten Ordnern kommt der spezifischere später.
  Ist `~/.gitconfig` ein Symlink, schreibt die App ins Ziel.
- Eine vorhandene `~/.gitconfig-<profil>`, die nicht von der App stammt (Header fehlt), überschreibt die App nicht.
- Bearbeitet man ein schon angewendetes Profil, schreibt die App Datei und Block automatisch neu. Löschen entfernt beides.
- **Übernehmen einer eigenen Regel** (beim ersten *Bearbeiten*; nur `gitdir:` mit festem Ordner, ohne Platzhalter): Die App legt ein Backup von `~/.gitconfig` an,
  entfernt die Sektion mit `git config --remove-section` und schreibt die Regel in den App-Block. Die eingebundene Datei
  (z. B. `~/.config/git/firma`) bleibt, wo sie ist, und wird zur Identitätsdatei des Profils (`configFile`). Darin ändert die App
  danach nur `user.name`, `user.email` und `core.sshCommand`, per `git config --file`. Andere Einstellungen wie `signingkey` und `[gpg]`
  bleiben erhalten. Vor jeder Änderung legt sie `<datei>.bak-<timestamp>` an. Löscht man das Profil, kommt die eigene Regel zurück; die Datei bleibt.
  Schlägt ein Schritt fehl, spielt sie das Backup zurück.
- **Standard-Identität:** Änderungen an `[user]` in `~/.gitconfig` laufen über `git config --file`, mit Backup.
- Außerhalb des Blocks ändert die App `~/.gitconfig` nur bei diesen beiden ausdrücklichen Aktionen.
- **Neue SSH-Keys** sind ed25519, liegen in `~/.ssh/` und haben keine Passphrase, weil sich eine Passphrase nicht sicher nicht-interaktiv übergeben lässt. Vorhandene Keys überschreibt die App nie.
  App und CLI zeigen nach dem Erzeugen, wie man nachträglich eine Passphrase setzt und sie im Schlüsselbund ablegt:
  `ssh-keygen -p -f <key>`, `ssh-add --apple-use-keychain <key>` und `UseKeychain yes` in `~/.ssh/config`.
- **Worktrees:** Es gilt der Ordner des Haupt-Repos, egal wo der Worktree liegt: für Git von selbst (`gitdir:`), für glab/gh über
  `git rev-parse --absolute-git-dir` im Startskript. Liegt das Haupt-Repo in keinem Ordner, zählt der aktuelle Pfad.
- **mate-Companions** aus `~/.mate/config.yaml` ordnet hanko automatisch zu, wenn genau ein aktiver Ordner passt: der, dessen Repos überwiegend
  denselben Git-Server nutzen (`origin`). Das geschieht beim App-Start, bei `hanko` (ohne `--json`) und nach dem Einrichten oder Ändern eines
  Ordners. Eigene Regeln, mit `hanko unlink` herausgenommene und mehrdeutige Companions bleiben unberührt. Ändern sich die aktiven Ordner, prüft hanko nur
  seine eigenen Zuordnungen neu; welche das sind, steht in `companions.json`. Jeder weitere Ordner bekommt eine eigene Regel im Block mit
  derselben Identitätsdatei.
- **Check:** Als Test-Repo dient der Ordner selbst oder sein erstes Unterverzeichnis mit `.git` (Haupt-Repos vor Worktrees). Geprüft werden
  `git config user.email`, `ssh -T git@<host>` mit dem Profil-Key (`BatchMode`, `StrictHostKeyChecking=yes`) und `glab auth status` bzw. `gh auth status`.

## Datenmodell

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

## glab-Details (geprüft mit glab 1.135)

- `--stdin` gibt es. **`--use-keyring` gibt es nicht.** Der Schlüsselbund ist Standard, Klartext nur mit `--insecure-storage`.
  Die App ruft `glab auth login --hostname <host> --git-protocol ssh --stdin` auf.
- **Achtung:** glab 1.135 beendet sich bei einem ungültigen Token mit Exit 0 und speichert es trotzdem. Deshalb fragt die App vor
  jedem Login den Server selbst (siehe *Token-Prüfung*); ein abgelehntes Token erreicht glab gar nicht erst.
- glab setzt beim ersten Login den Default-Host auf diesen Host, solange für gitlab.com nichts hinterlegt ist. Das ist glab-Standard.

## gh-Details (geprüft mit gh 2.107)

- Aufruf: `gh auth login --hostname <host> --git-protocol ssh --skip-ssh-key --with-token`, das Token kommt über stdin.
  gh prüft das Token selbst und speichert ein ungültiges gar nicht erst. Erwartet wird ein **classic** PAT mit `repo`, `read:org` und `gist`.
- Den Status liest die App als JSON (`gh auth status --hostname <host> --json hosts`).
- gh speichert Tokens im Schlüsselbund pro Server und Konto, dazu das Token des aktiven Kontos noch einmal pro Server. Diesen Eintrag
  lesen alle Konfigurationen. Für **Ordner** nutzt hanko ihn deshalb nicht: Jeder GitHub-Ordner hat sein eigenes Token in einem
  hanko-Eintrag (Dienst `hanko-gh`, Konto = Profil-ID), geschrieben über `security -i` (stdin). Das Startskript und die App geben es gh
  als `GH_TOKEN` mit (GitHub Enterprise Server: `GH_ENTERPRISE_TOKEN` + `GH_HOST`). So geht ein Token pro Organisation, auch für dasselbe
  Konto. `gh auth login` läuft nur noch für ältere Anmeldungen; die räumt hanko beim nächsten Anmelden des Ordners auf.
- Damit Token-Variablen in der Umgebung (`GH_TOKEN`, `GITLAB_TOKEN`, …) den Status nicht verfälschen, entfernt die App sie für die CLI-Aufrufe.

## Token-Prüfung vor dem Login

Bevor glab/gh etwas speichern und bevor hanko eine Anmeldung ändert, fragt die App den Server, wem das Token gehört:
`curl -H @- https://<host>/api/v4/user` (GitLab) bzw. `https://api.github.com/user` / `https://<host>/api/v3/user` (GitHub).
Das Token geht dabei als Header über **stdin** an curl, nie als Argument. Lehnt der Server ab (401, 403, fehlende Rechte), ist nichts
verändert, auch die globale Anmeldung nicht. Bei GitHub-Classic-Tokens prüft hanko zusätzlich die Scopes `repo` und `read:org`.

## glab/gh pro Ordner

- Jeder Ordner hat eigene glab/gh-Konfigurationsordner unter `~/Library/Application Support/io.github.timosg.hanko/cli/<profil-id>/{gh,glab}`
  (`GH_CONFIG_DIR`/`GLAB_CONFIG_DIR`). Darin stehen keine Tokens; die liegen weiter im macOS-Schlüsselbund.
- Startskripte `…/io.github.timosg.hanko/bin/{gh,glab}` suchen den aktuellen Ordner (`pwd -P`, in Worktrees das Haupt-Repo) in `folders.tsv` (spezifischster zuerst), setzen
  den passenden Config-Ordner und starten das echte Programm. Außerhalb aller Ordner zeigen sie auf einen leeren Ordner (`cli/none`),
  also keine Anmeldung, und lehnen `auth login` ab (bei gh auch `auth token` und `auth git-credential`, die sonst das Token einer
  noch vorhandenen globalen Anmeldung aus dem Schlüsselbund holen).
- Bei GitHub Enterprise Server bricht das gh-Skript ab, wenn ein Argument oder `GH_REPO` einen anderen Server nennt: gh würde ihm das
  Token schicken. Server in gh-Aliasen und -Erweiterungen erkennt es nicht.
- Links in `~/.local/bin` bringen die Skripte in den `PATH`, ohne Shell-Dateien zu ändern. Fremde `gh`/`glab` dort überschreibt hanko nie.
  Nach dem Einrichten startet hanko `zsh -lic`, `zsh -lc` und `bash -lc` (so arbeiten Terminals, Skripte und Agenten) und meldet, wo
  zuerst ein anderes `gh` kommt.
- Nur als Ausweichlösung, wenn `~/.local/bin` nicht vorn steht: `hanko shell install --shell-files` schreibt einen markierten Block
  (`# >>> hanko >>>` … `# <<< hanko <<<`) in die Startdateien von zsh und bash, mit Sicherung `<datei>.bak-<zeitstempel>`. Den Block
  früherer Versionen in `~/.zshrc` entfernt `hanko shell install`, sobald die Links allein reichen.
- Ein Config-Ordner entsteht erst beim Anmelden. Ordner ohne Anmeldung fragt hanko gar nicht erst bei glab/gh ab.
- Beim Anmelden in einem Ordner entfernt hanko (nach der Token-Prüfung) eine globale Anmeldung für denselben Server; sie würde sonst
  überall gelten. Übrige globale Anmeldungen zeigt „Alle anderen Ordner“ zum Entfernen an.
- **Geteilte Schlüsselbund-Einträge:** glab speichert ein Token pro Server (`glab:<host>`), gh eines pro Server und Konto plus das des aktiven Kontos pro Server, egal in
  welchem Config-Ordner (bei GitHub nur noch für die globale Anmeldung und ältere Ordner-Logins). Beim Abmelden (Ordner, global, Ordner löschen, Deinstallation) löscht hanko einen Eintrag nur, wenn keine
  andere Konfiguration ihn nutzt; sonst vergisst nur die eine Konfiguration den Server. Die Entscheidung trifft `cliscope::release`
  (mit Tests).
- **Grenze (nur GitLab):** Ordner auf demselben Server nutzen dasselbe glab-Konto. Gehört ein neues Token zu einem anderen Konto als dem,
  mit dem ein anderer Ordner dort angemeldet ist, lehnt hanko den Login ab, statt den anderen Ordner still umzustellen.
- Lässt sich eine Anmeldung beim Löschen oder Umstellen eines Ordners nicht entfernen, zeigt hanko eine Warnung (statt sie zu verschweigen).
- Programme, die glab/gh direkt über den vollen Pfad aufrufen, umgehen die Skripte und sehen die globale Konfiguration. Ist die leer, gibt es
  auch dort keine Anmeldung.

## hanko entfernen

*Technische Details → hanko vollständig entfernen* zeigt zuerst genau an, was passiert, und macht dann alles rückgängig:
selbst eingerichtete Ordner bekommen ihre Regel zurück, der hanko-Block in `~/.gitconfig` und die eigenen `~/.gitconfig-<name>`
verschwinden (ein Schreibvorgang mit Sicherung; schlägt er fehl, passiert nichts weiter), die glab/gh-Anmeldungen der Ordner
werden abgemeldet, Links in `~/.local/bin`, Startskripte und Blöcke in Shell-Dateien entfernt, zuletzt `~/Library/Application Support/io.github.timosg.hanko/`
gelöscht. Gelöscht wird dieser Ordner nur, wenn er nachweislich hanko gehört:
 kein Symlink, nicht `$HOME` oder darüber und nur hankos eigene Einträge (`profiles.json`, `folders.tsv`, `companions.json`, `known_hosts`, `.lock`, `app.lock`, `app.sock`, `bin/`, `cli/`).
 Sonst bricht der Rückbau ab, bevor sich etwas ändert, z. B. bei einem falsch gesetzten `HANKO_DATA_DIR`. **Bleiben:** SSH-Schlüssel (evtl. schon bei GitLab/GitHub eingetragen) und alle Sicherungen. Danach die App in den Papierkorb.

## Sicherheit

- Das Frontend hat keinen Shell-, FS- oder Opener-Zugriff. Die Capability erlaubt nur die eigenen Commands und `core:window:allow-start-dragging` für die Overlay-Titelleiste
  (`build.rs` → `AppManifest::commands`, `capabilities/default.json`). Dazu kommt eine strikte CSP.
- Das Token geht diesen Weg: Passwortfeld (wird sofort geleert) → IPC → stdin von curl (Prüfung) und glab/gh. Es steht nie in argv (gh bekommt das Token des Ordners als Env-Variable, siehe oben), wird nie geloggt
  oder gespeichert. Den Puffer überschreibt die App danach mit Nullen. Fehlerausgaben werden redigiert. Nach dem Login prüft die App,
  dass das Token nicht im Klartext in der glab-Config gelandet ist.
- Alle Eingaben werden validiert (keine Steuerzeichen, Anführungszeichen oder Leerzeichen in Pfaden, Hostnamen nur `[a-z0-9.-]` ohne führendes `-`).
  So lässt sich nichts in die gitconfig und keine Argumente einschleusen.
- Der SSH-Check vertraut keinem Server beim ersten Kontakt (`StrictHostKeyChecking=yes`) und schreibt nichts in `~/.ssh/known_hosts`.
  Für github.com und gitlab.com bringt hanko die veröffentlichten ed25519-Host-Keys mit (`known_hosts` im Datenordner); andere Server
  müssen schon in `~/.ssh/known_hosts` stehen, sonst erklärt der Check, wie man den Fingerprint einmal selbst prüft und bestätigt.
- CSP: nur eigene Skripte, Styles, Fonts und Bilder, IPC als einzige Verbindung, dazu `object-src`, `base-uri`, `form-action` und
  `frame-ancestors` auf `'none'`. `style-src` braucht `'unsafe-inline'`: sonner, motion und Base UI fügen zur Laufzeit `<style>`-Elemente ein.
  Da die App keine fremden Inhalte lädt und React alles escapt, gibt es dafür keinen Einschleusungsweg.

Sicherheitslücken bitte vertraulich melden, siehe [SECURITY.md](SECURITY.md).

## Lizenz

[MIT](LICENSE). Die Lizenzen der eingebauten Pakete und Schriften liegen jedem Release als `THIRD-PARTY-LICENSES.txt` bei.
