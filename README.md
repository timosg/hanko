# hanko 判子

**Pro Ordner die richtige Git-Identität. Ohne Umschalten.**

> **English:** hanko is a macOS command-line tool with an optional window (`hanko app`). It sets your Git identity, SSH key and
> `gh`/`glab` login per folder, so work and private repositories never mix. Tokens stay in the macOS keychain. The interface and
> the documentation are in German.

Ein Commit im Firmenprojekt, und darunter steht deine private E-Mail-Adresse. Damit das nicht passiert, sagst du hanko einmal pro
Ordner, wer du dort bist:

| | `~/code/firma` | `~/code/oss` |
|---|---|---|
| **Commits als** | `mara@firma.example` | `mara@users.noreply.github.com` |
| **SSH-Schlüssel** | `id_ed25519_firma` | `id_ed25519_oss` |
| **Angemeldet bei** | GitLab der Firma (`glab`) | GitHub (`gh`) |

Danach wechselst du nur noch den Ordner. Name, E-Mail, Schlüssel und Anmeldung wechseln mit.

Der Name kommt vom *Hanko*, dem japanischen Namensstempel, den man dort setzt, wo andere unterschreiben. hanko gibt jedem deiner
Ordner seinen eigenen Stempel.

## Installieren

hanko läuft auf macOS. Mit Homebrew, sobald das erste [Release](https://github.com/timosg/hanko/releases) da ist:

```sh
brew install timosg/tap/hanko
```

<details>
<summary>Aus dem Quellcode bauen</summary>

Du brauchst [Rust](https://rustup.rs), [Bun](https://bun.sh) und die Xcode Command Line Tools.

```sh
git clone https://github.com/timosg/hanko.git
cd hanko
bun install
bun run tauri build        # → target/release/hanko
mkdir -p ~/.local/bin && install -m 755 target/release/hanko ~/.local/bin/hanko
```

`~/.local/bin` muss im `PATH` stehen. Nur den Befehl ohne Fenster baust du mit `cargo install --path crates/hanko-cli`, dafür reicht Rust.

</details>

Lädst du das Archiv stattdessen mit dem Browser herunter, blockiert macOS den Start, weil hanko nicht mit einer Developer-ID signiert
ist. Wie du die Datei prüfst und freigibst, steht in der [Installationsanleitung](https://timosg.github.io/hanko/start/installation/).

## Loslegen

```sh
# 1. Ordner einrichten, mit neuem SSH-Schlüssel und GitLab-Anmeldung
hanko add ~/code/firma --email du@firma.de --new-key --gitlab git.firma.de

# 2. Public Key kopieren und beim Git-Server unter „SSH Keys“ einfügen
hanko key firma --copy

# 3. Token hinterlegen, die Eingabe bleibt verdeckt
hanko login firma

# 4. glab und gh im Terminal pro Ordner anmelden (einmalig)
hanko shell install

# 5. Prüfen, ob E-Mail, SSH und Anmeldung stimmen
hanko check firma
```

Lieber klicken? `hanko app` öffnet dasselbe als Fenster. Terminal und App zeigen immer denselben Stand.

Du hast schon eigene `includeIf`-Regeln in `~/.gitconfig`? hanko zeigt sie an und ändert sie erst, wenn du sie mit `hanko adopt`
übernimmst.

## Die wichtigsten Befehle

| Befehl | |
|---|---|
| `hanko` | Alle Ordner mit Identität, Schlüssel und Anmeldung |
| `hanko which` | Welche Identität gilt hier gerade? |
| `hanko add <ordner>` | Ordner einrichten |
| `hanko edit <ordner>` | Ordner ändern |
| `hanko login <ordner>` | `glab` oder `gh` für diesen Ordner anmelden |
| `hanko check <ordner>` | E-Mail, SSH und Anmeldung prüfen |
| `hanko global set` | Identität für alle anderen Ordner festlegen |
| `hanko app` | Die App öffnen |
| `hanko uninstall` | Alles rückgängig machen |

`hanko --help` zeigt alle Befehle, `--json` gibt maschinenlesbar aus. Mehr dazu in der
[Befehlsübersicht](https://timosg.github.io/hanko/cli/befehle/).

## Was hanko auf deinem Mac ändert

- **Git:** hanko schreibt normale `includeIf`-Regeln in einen eigenen, markierten Block in `~/.gitconfig`. Nichts läuft im
  Hintergrund. Vor jeder Änderung legt hanko eine Sicherung an.
- **Außerhalb des Blocks** ändert hanko nur etwas, wenn du deine Standard-Identität setzt oder eine eigene Regel übernimmst.
- **Tokens** liegen im macOS-Schlüsselbund, nie in einer Datei und nie im Log. Bevor hanko ein Token speichert, prüft es beim
  Server, ob es gültig ist.
- **`glab` und `gh`** sind nach `hanko shell install` nur noch in deinen Ordnern angemeldet. Bei GitHub hat jeder Ordner sein
  eigenes Token, bei GitLab teilen sich alle Ordner auf demselben Server ein Konto.
- **Rückweg:** `hanko uninstall` zeigt zuerst, was passiert, und macht dann alles rückgängig. SSH-Schlüssel und Sicherungen bleiben.

Die Details stehen in der Dokumentation: [~/.gitconfig](https://timosg.github.io/hanko/konzepte/gitconfig/),
[glab und gh pro Ordner](https://timosg.github.io/hanko/konzepte/glab-gh/),
[Worktrees und Companions](https://timosg.github.io/hanko/konzepte/worktrees-companions/),
[Sicherheit](https://timosg.github.io/hanko/mehr/sicherheit/).

## Entwickeln

```sh
bun install
bun run app                # App aus dem Quellcode starten
bun run dev                # Oberfläche im Browser, mit Testdaten
cargo test --workspace     # Tests, mit echtem git in einem temporären HOME
```

Wie das Projekt aufgebaut ist und wie ein Release entsteht, steht unter
[Entwicklung](https://timosg.github.io/hanko/mehr/entwicklung/). Wie hanko intern arbeitet, steht unter
[Interna](https://timosg.github.io/hanko/mehr/interna/).

Eine Sicherheitslücke gefunden? Melde sie bitte vertraulich, siehe [SECURITY.md](SECURITY.md).

## Lizenz

[MIT](LICENSE). Die Lizenzen der eingebauten Pakete und Schriften liegen jedem Release als `THIRD-PARTY-LICENSES.txt` bei.
