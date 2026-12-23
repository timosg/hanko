---
title: Die Oberfläche
description: Hauptbildschirm, Ordner-Sheet, Technische Details.
sidebar:
  order: 1
---

`hanko app` öffnet die Oberfläche in einem eigenen Fenster.

Der Hauptbildschirm zeigt eine Zeile pro Ordner, darunter, was überall sonst gilt.

## Eine Zeile pro Ordner

Links **Git** (Name, E-Mail, SSH-Schlüssel), rechts **CLI** (glab/gh-Anmeldung). Fehlt etwas, behebst du es direkt in der Zeile,
zum Beispiel mit **Anmelden**.

## Ein Ordner im Detail

Ein Klick auf einen Ordner öffnet ein Sheet:

- **Status** mit Aktionen: Aktivieren, Schlüssel erzeugen, Public Key kopieren, Anmelden, Prüfen.
- **Einstellungen**: Name, E-Mail, Ordner, Schlüssel, GitLab/GitHub. Ein aktiver Ordner wird beim Speichern sofort neu geschrieben.
- **Technische Details**, eingeklappt: die genaue Regel und die Identitätsdatei.

## Neuer Ordner

Vier Schritte: Ordner (tippen oder mit „Wählen…“ im Finder aussuchen), Identität, SSH-Schlüssel, Token. Danach richtet ein Klick alles ein und zeigt, welcher Schritt fehlschlägt.

## Alle anderen Ordner

Darunter steht, was überall sonst gilt:

- die **Standard-Identität** (`[user]` in `~/.gitconfig`), direkt dort änderbar
- übrige **globale glab/gh-Anmeldungen**, die du entfernen kannst, damit es außerhalb deiner Ordner keine Anmeldung gibt

## Selbst eingerichtete Ordner

Regeln, die schon in `~/.gitconfig` standen, erscheinen als normale Zeile mit dem Hinweis *von dir eingerichtet*. Beim ersten
**Bearbeiten** fragt die App einmal nach und übernimmt die Regel. Siehe [Bestehende Regeln](../../konzepte/bestehende-regeln/).

## Technische Details

Alle `include`- und `includeIf`-Regeln aus `~/.gitconfig`, der Stand der glab/gh-Startskripte und **hanko vollständig entfernen**.

:::tip[Browser-Vorschau]
Beim Entwickeln zeigt `bun run dev` die Oberfläche im Browser mit Testdaten, ohne deine echte Konfiguration zu lesen.
:::
