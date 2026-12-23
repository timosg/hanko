---
title: Entwicklung
description: Aufbau des Projekts, Tests, Mitmachen.
sidebar:
  order: 3
---

## Loslegen

```sh
bun install
bun run app                       # App aus dem Quellcode starten, mit Hot Reload
bun run dev                       # Oberfläche im Browser, mit Testdaten
bun run tauri build               # → target/release/hanko, CLI und App in einer Datei
cargo run -p hanko-cli -- status  # CLI aus dem Quellcode
cargo test --workspace            # Rust-Tests, mit echtem git in einem temporären HOME
```

Einige Tests brauchen Netz und Schlüsselbund und laufen deshalb nur auf Wunsch. Sie prüfen, dass ungültige Tokens abgelehnt werden:

```sh
GIM_TEST_HOST=gitlab.com cargo test -p hanko-core glab::tests -- --ignored
cargo test -p hanko-core gh::tests -- --ignored
```

Mit eigenem `HOME` und Datenordner probierst du die CLI aus, ohne deine echte Konfiguration anzufassen:

```sh
HOME=$(mktemp -d) HANKO_DATA_DIR=/tmp/hanko-test cargo run -p hanko-cli -- add ~/code/x --email a@b.de --name A
```

Bei jedem Pull Request laufen Tests, clippy und Build, dazu `cargo audit` und `bun audit`. Die beiden Audits laufen auch wöchentlich und vor jedem Release.

## Aufbau

Ein Cargo-Workspace mit drei Crates:

| Crate | |
|---|---|
| `crates/hanko-core` | Alles, was hanko tut, ohne Oberfläche: gitconfig, Ordner, SSH, glab/gh, Prüfung, Deinstallation |
| `crates/hanko-cli` | Der Befehl `hanko` (clap), Ausgabe als Text oder `--json` |
| `src-tauri` | Das ausgelieferte `hanko`: die CLI, dazu die App hinter `hanko app` |

Die Oberfläche in `src/` nutzt React 19, Tailwind v4, Base UI und motion. Was in den einzelnen Dateien steckt, zeigen die
[Interna](../interna/).

## Releases

Erhöhe `version` in `Cargo.toml`, `package.json` und `src-tauri/tauri.conf.json`, committe und pushe dann den passenden Tag:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

`.github/workflows/release.yml` testet, prüft die Abhängigkeiten auf bekannte Lücken und baut für Apple Silicon und Intel. Danach legt
der Workflow das Release mit Archiven, Herkunftsnachweis und Homebrew-Formula an. Findet das Audit eine Lücke, entsteht kein Release.

### Formula in den Tap bringen

Ohne weitere Einrichtung kopierst du `hanko.rb` aus dem Release nach `Formula/` in `timosg/homebrew-tap`. Damit der Workflow das
übernimmt, richte einmal einen Deploy Key ein:

1. Erzeuge ein Schlüsselpaar: `ssh-keygen -t ed25519 -N "" -f tap_key`.
2. Trage `tap_key.pub` im Tap-Repo als *Deploy key* mit Schreibrecht ein.
3. Lege in `timosg/hanko` unter *Settings → Environments* das Environment `homebrew-tap` an. Trage dich als *Required reviewer* ein
   und lasse nur Tags `v*` zu.
4. Speichere dort den Inhalt von `tap_key` als Secret `TAP_DEPLOY_KEY`. Als Repo-Secret bekäme ihn jeder Workflow ohne Freigabe.

## Diese Dokumentation

Die Seite liegt in `docs/` und ist mit [Astro](https://astro.build) und [Starlight](https://starlight.astro.build) gebaut.

```sh
cd docs
bun install
bun run dev       # http://localhost:4321/hanko/
bun run build     # → docs/dist
```

Ein Push auf `main`, der `docs/` ändert, baut die Seite und veröffentlicht sie über GitHub Pages. Dafür muss im Repo unter
*Settings → Pages → Source* „GitHub Actions“ gewählt sein.
