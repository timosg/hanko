---
title: Bestehende Regeln übernehmen
description: Was hanko mit includeIf-Regeln macht, die du selbst geschrieben hast.
sidebar:
  order: 4
---

Viele haben schon eigene `includeIf`-Regeln in `~/.gitconfig`. hanko liest sie und zeigt sie als normale Ordner an, mit dem Hinweis
*von dir eingerichtet*. Angefasst werden sie erst, wenn du es willst.

```sh
hanko rules            # alle Regeln, auch die eigenen
hanko adopt ~/code/kunde
```

In der App passiert das beim ersten **Bearbeiten**: Die App fragt einmal nach und übernimmt die Regel dann.

## Was beim Übernehmen passiert

1. hanko legt ein Backup von `~/.gitconfig` an.
2. Es entfernt die Sektion mit `git config --remove-section` und schreibt die Regel in den hanko-Block.
3. Die eingebundene Datei (z. B. `~/.config/git/kunde`) **bleibt, wo sie ist**, und wird zur Identitätsdatei des Ordners.

Schlägt ein Schritt fehl, spielt hanko das Backup zurück.

## Was hanko danach in der Datei ändert

Nur `user.name`, `user.email` und `core.sshCommand`, jeweils per `git config --file`. Alles andere, etwa `signingkey` oder ein
`[gpg]`-Abschnitt, bleibt erhalten. Vor jeder Änderung legt hanko `<datei>.bak-<zeitstempel>` an.

Entfernst du den Ordner später aus hanko, kommt deine eigene Regel zurück in deinen Teil von `~/.gitconfig`. Die Datei bleibt.

## Verschachtelte Ordner

Git nimmt die **letzte** passende Regel. Hast du eigene Regeln für `~/code/` und `~/code/kunde/`, übernimm zuerst den inneren Ordner,
dann den äußeren. Andersherum würde der hanko-Block deine Regel für `~/code/kunde/` überstimmen. hanko lehnt das ab, ändert nichts und
nennt den Ordner, der zuerst dran ist. Dasselbe gilt, wenn du mit `hanko add` einen Ordner um eine eigene Regel herum anlegst.

## Was sich übernehmen lässt

- Nur `gitdir:`-Regeln mit festem Ordner, ohne Platzhalter wie `*` oder `**`.
- Ein Schlüssel in `core.sshCommand` muss ein absoluter Pfad oder `~/…` sein, ohne Anführungszeichen und Variablen.

Alles andere zeigt hanko unter *Technische Details* an, lässt es aber unverändert.
