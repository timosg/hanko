---
title: Die App
description: Ordner einrichten, prüfen und ändern, ohne Terminal-Befehle.
sidebar:
  order: 1
---

`hanko app` öffnet die App in einem eigenen Fenster. Oben steht eine Zeile pro Ordner, darunter das, was überall sonst gilt.

## Eine Zeile pro Ordner

Links steht **Git** mit Name, E-Mail und SSH-Schlüssel, rechts **CLI** mit der glab/gh-Anmeldung. Fehlt etwas, behebst du es direkt in
der Zeile, zum Beispiel mit **Anmelden**.

## Ein Ordner im Detail

Klicke auf einen Ordner, um alles darüber zu sehen:

- **Status** mit Aktionen: Aktivieren, Schlüssel erzeugen, Public Key kopieren, Anmelden, Prüfen.
- **Einstellungen**: Name, E-Mail, Ordner, Schlüssel, GitLab/GitHub. Bei einem aktiven Ordner gelten Änderungen sofort nach dem Speichern.
- **Technische Details**, eingeklappt: die genaue Regel und die Identitätsdatei.

## Neuer Ordner

Du gehst vier Schritte durch: Ordner, Identität, SSH-Schlüssel und Token. Den Ordner tippst du ein oder suchst ihn mit **Wählen…** im
Finder aus. Danach richtet ein Klick alles ein. Schlägt ein Schritt fehl, siehst du, welcher.

## Alle anderen Ordner

Hier siehst du, was außerhalb deiner Ordner gilt:

- die **Standard-Identität** (`[user]` in `~/.gitconfig`), direkt dort änderbar
- übrige **globale glab/gh-Anmeldungen**, die du entfernen kannst, damit es außerhalb deiner Ordner keine Anmeldung gibt

## Ordner, die du selbst eingerichtet hast

Eigene Regeln, die schon in `~/.gitconfig` standen, erscheinen als normale Zeile mit dem Hinweis *von dir eingerichtet*. Beim ersten
**Bearbeiten** fragt die App einmal nach und übernimmt die Regel. Siehe [Bestehende Regeln](../../konzepte/bestehende-regeln/).

## Technische Details

Hier findest du alle `include`- und `includeIf`-Regeln aus `~/.gitconfig`, den Stand der glab/gh-Startskripte und
**hanko vollständig entfernen**.
