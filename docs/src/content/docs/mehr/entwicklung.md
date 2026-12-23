---
title: Entwicklung
description: Aufbau des Projekts, Tests, Mitmachen.
sidebar:
  order: 3
---

## Loslegen

```sh
bun install
bun run app                       # Fenster aus dem Quellcode starten
bun run dev                       # UI-Vorschau im Browser mit Testdaten
cargo run -p hanko-cli -- status  # CLI aus dem Quellcode
cargo test --workspace            # Rust-Tests, inkl. echtem git gegen temporäres HOME
```

Bei jedem Pull Request laufen in der CI Tests, clippy und Build, dazu `cargo audit` und `bun audit` (auch wöchentlich und vor jedem Release).

## Aufbau

Ein Cargo-Workspace mit drei Crates:

| Crate | |
|---|---|
| `crates/hanko-core` | Alles, was hanko tut, ohne Oberfläche: gitconfig, Profile, SSH, glab/gh, Checks, Deinstallation |
| `crates/hanko-cli` | Der Befehl `hanko` (clap), Ausgabe als Text oder `--json` |
| `src-tauri` | Das ausgelieferte `hanko`: die CLI, dazu das Fenster hinter `hanko app` |

Die Oberfläche in `src/` nutzt React 19, Tailwind v4, Base UI und motion.

## Releases

Ein Tag `v<version>` baut über `.github/workflows/release.yml` Archive für Apple Silicon und Intel samt Homebrew-Formula. Die
einmaligen Schritte dafür stehen in der [README](https://github.com/timosg/hanko#veröffentlichen).

## Diese Dokumentation

Die Seite liegt in `docs/` und ist mit [Astro](https://astro.build) und [Starlight](https://starlight.astro.build) gebaut.

```sh
cd docs
bun install
bun run dev       # http://localhost:4321/hanko/
bun run build     # → docs/dist
```

Ein Push auf `main`, der `docs/` ändert, baut die Seite und veröffentlicht sie über GitHub Pages.
