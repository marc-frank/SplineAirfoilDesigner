# SplineAirfoilDesigner: deutsche (de) Texte für Dateiaktionen: Öffnen, Lesen, Speichern und Exportieren von Dateien, Ordnern und Projekten, zuletzt geöffnete Dateien, Einfügen und Ablegen, mit ihren Status-, Fehler- und Dialogtexten (Fluent).
#
# Jede Id in dieser Datei beginnt mit "actions-"; Ids sind über alle
# .ftl-Dateien eindeutig (ein Test schlägt bei Wiederholung fehl).
# Textregeln wie in main.ftl.

## Punkte eines Profils, wie Meldungen sie nennen (actions.rs)

actions-points = { $points ->
        [one] { $points } Punkt
       *[other] { $points } Punkte
    }
actions-points-in-equal-sections = { $points ->
        [one] { $points } Punkt
       *[other] { $points } Punkte
    } in { $sections } Abschnitten zu je { $size }
actions-points-in-sections = { $points ->
        [one] { $points } Punkt
       *[other] { $points } Punkte
    } in { $sections } Abschnitten zu { $sizes }

## Dateien und Ordner öffnen

actions-dialog-open = Öffnen
actions-dialog-open-folder = Ordner mit Profilen öffnen
actions-dialog-open-project = Projekt öffnen
actions-filter-airfoils-and-projects = Profile und Projekte
actions-filter-airfoil-data = Profildaten
actions-filter-spline-project = Spline-Projekt
actions-filter-spline-data = Spline-Daten
actions-filter-all-files = Alle Dateien
actions-cannot-open = { $name } kann nicht geöffnet werden: { $reason }
actions-cannot-open-no-extension = Dateien ohne Endung können nicht geöffnet werden. Unterstützt werden Profile (.dat) und Projekte (.{ $project }).
actions-cannot-open-type = { $ext }-Dateien können nicht geöffnet werden. Unterstützt werden Profile (.dat) und Projekte (.{ $project }).
actions-not-an-airfoil = { $name } kann nicht geöffnet werden: Es ist keine Profildatei (.dat)
actions-no-airfoils-in = Keine Profile in { $folder }: Der Ordner enthält keine .dat-Dateien
actions-no-airfoils-in-folders = Keine Profile in den { $count } Ordnern: Sie enthalten keine .dat-Dateien
actions-folder-unread = Der Ordner { $folder } kann nicht gelesen werden: { $reason }
actions-no-coordinates = Keine Koordinaten in { $name }: Die Datei muss je Zeile einen Punkt als x-y-Paar enthalten
actions-not-found = { $path } nicht gefunden. Verschoben oder umbenannt? Am neuen Ort öffnen (Strg+O).
actions-opening-files = { $count ->
        [one] { $count } Datei wird geöffnet
       *[other] { $count } Dateien werden geöffnet
    }
actions-opening = { $name } wird geöffnet
actions-open-cancelled = Öffnen abgebrochen
# $placed: none oder aligned.
actions-loaded-airfoils =
    { $count ->
        [one] { $count } Profil
       *[other] { $count } Profile
    } { $placed ->
        [aligned] geladen, ausgerichtet
       *[none] geladen
    }
# $status: actions-loaded-airfoils; $corrected der $count geladenen
# Profile mit Korrekturen.
actions-loaded-corrected =
    { $status }, { $count ->
        [one] korrigiert
       *[other] davon { $corrected } korrigiert
    }
# $status: actions-loaded-airfoils oder actions-loaded-corrected.
actions-loaded-some-unread = { $status }. { $count ->
        [one] { $count } konnte nicht gelesen werden
       *[other] { $count } konnten nicht gelesen werden
    }.
# Der Status nach dem Laden eines Profils: „e387 geladen: 61 Punkte“.
# $action: loaded, pasted oder created; $corrections: none, read, its,
# both, all oder some ($made von $all); $placed: none oder aligned;
# $points: actions-points.
actions-airfoil-status =
    { $corrections ->
        [read] { $name } ohne Korrekturen
        [its] { $name } mit seiner Korrektur
        [both] { $name } mit beiden Korrekturen
        [all] { $name } mit allen { $all } Korrekturen
        [some] { $name } mit { $made } von { $all } Korrekturen
       *[none] { $name }
    } { $action ->
        [pasted] eingefügt
        [created] erstellt
       *[loaded] geladen
    }{ $placed ->
        [aligned] , ausgerichtet: { $points }
       *[none] : { $points }
    }
actions-opened-project =
    { $name } mit { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profilen
    } und { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufen
    } { $listed ->
        [none] geöffnet
        [all] geöffnet. Das Meldungsprotokoll führt die beim Import { $changes ->
            [one] vorgenommene Änderung
           *[other] vorgenommenen Änderungen
        } auf.
       *[last] geöffnet. Das Meldungsprotokoll führt die letzten { $kept } der { $changes } beim Import vorgenommenen Änderungen auf.
    }

# Erneut geöffnet, nachdem seine Änderungen in die Datei gespeichert wurden:
# Sie enthält das Projekt, wie es ist, und es bleibt geöffnet.
actions-saved-open = { $name } gespeichert; es ist das geöffnete Projekt

## Profile des Projekts

actions-run-aligned = Lauf { $run } an seiner angepassten Kurve ausgerichtet
actions-run-reverted = Lauf { $run } auf die unveränderten Punkte des Profils zurückgesetzt

# Ausrichten: das Symbol des Laufprotokolls, sein Fenster mit der Wahl aus
# dreien (die Zellen sind core-cell-align-*), die Untermenüs von Bearbeiten
# und des Zeilenmenüs.
actions-align-name = Profile ausrichten
actions-align-icon-tip = Alle oder die ausgewählten Profile an ihren Daten oder ihrer Kurve ausrichten oder zurücksetzen
actions-align-title = Ausrichten an
actions-align-all = { $count ->
        [one] { $count } Profil im Projekt
       *[other] Alle { $count } Profile
    }
# $rows: runlog-rows-*.
actions-align-selected = Ausgewählt: { $rows }
actions-align-nothing-selected = Ausgewählt
actions-align-select-first = Zuerst Profile oder Läufe im Laufprotokoll auswählen
actions-align-original-tip = Wie eingelesen: die Punkte dort, wo die Datei sie hat
actions-align-data-tip = Nach der Sehne der Profilpunkte: Vorderkante bei (0, 0), Hinterkante bei (1, 0)
actions-align-curve-tip =
    Nach der Sehne der Kurve jedes Laufs: Nase bei (0, 0), Hinterkante bei (1, 0).
    Ein noch nicht angepasstes Profil wird bis dahin an seinen Daten ausgerichtet
actions-align-note = Die Punkte bleiben wie eingelesen, „Original“ stellt sie genau wieder her. Neue Läufe werden wie ihr Profil ausgerichtet.
actions-align-menu-original = &Original
actions-align-menu-data = An &Daten ausrichten
actions-align-menu-curve = An &Kurve ausrichten
# Dasselbe für die Auswahl, darunter in Bearbeiten > Ausrichten: andere Zugriffstasten.
actions-align-menu-selected-original = O&riginal
actions-align-menu-selected-data = An D&aten ausrichten
actions-align-menu-selected-curve = An K&urve ausrichten
# $what: die Profile und Läufe (runlog-rows-*); $to: original, data oder curve.
actions-aligned = { $to ->
        [data] An Daten ausgerichtet: { $what }
        [curve] An Kurve ausgerichtet: { $what }
       *[original] Auf Original zurückgesetzt: { $what }
    }
# $status: actions-aligned; $count: Profile und Läufe ohne Sehne.
actions-aligned-some = { $status }. { $count } ohne Sehne { $count ->
        [one] bleibt
       *[other] bleiben
    } unverändert.
actions-align-none = { $count ->
        [0] Nichts auszurichten
       *[other] Nichts ausgerichtet: { $count } ohne Sehne
    }

actions-new-project = Neues Projekt
actions-new-project-cancelled = Abgebrochen: Das Projekt bleibt geöffnet
actions-pasted-source = Das eingefügte Profil
# Warum nichts kopiert oder eingefügt wurde: ein Grund nach einem Doppelpunkt.
actions-clipboard-in-use = Ein anderes Programm verwendet die Zwischenablage
actions-clipboard-unread = Die Zwischenablage konnte nicht gelesen werden: { $reason }
actions-copy-failed = Kopieren fehlgeschlagen: { $reason }
actions-no-coordinates-pasted = Keine Profilkoordinaten in der Zwischenablage: je Zeile einen Punkt als x-y-Paar kopieren
actions-cannot-create-naca = Das Profil kann nicht erstellt werden: { $reason }

## Profile entfernen und Läufe löschen

# Der Satz nach allem, was löscht oder entfernt: Der Menüpunkt nennt, was
# er zurückholt („2 gelöschte Läufe wiederherstellen“).
actions-restore-hint = Bearbeiten > Wiederherstellen macht das rückgängig.
actions-remove-airfoil-title = Profil entfernen
actions-remove-airfoil-question =
    { $count ->
        [one] { $name } mit seinem Lauf aus dem Projekt entfernen oder seinen Lauf löschen und das Profil behalten?
       *[other] { $name } mit seinen { $count } Läufen aus dem Projekt entfernen oder seine { $count } Läufe löschen und das Profil behalten?
    }
actions-remove-named = { $name } entfernen
actions-remove-airfoil = Profil entfernen
actions-remove-airfoils = { $count } Profile entfernen
actions-remove-airfoils-title = { $count ->
        [one] Profil entfernen
       *[other] Profile entfernen
    }
actions-delete-runs-title = { $count ->
        [one] Lauf löschen
       *[other] Läufe löschen
    }
actions-delete-searches-title = { $count ->
        [one] Toleranzsuche löschen
       *[other] Toleranzsuchen löschen
    }
actions-delete-runs-or-airfoils-title = { $count ->
        [one] Läufe löschen oder Profil entfernen
       *[other] Läufe löschen oder Profile entfernen
    }
actions-delete-runs-question = { $runs } Läufe aus dem Projekt löschen?
actions-delete-run-question = Lauf { $number } von { $name } löschen?
actions-delete-run-button = Lauf { $number } löschen
actions-delete-searches-question = { $searches } Toleranzsuchen aus dem Projekt löschen?
actions-delete-search-question = { $runs ->
        [0] Suche { $number }
        [one] Suche { $number } und ihren Lauf { $run }
       *[other] Suche { $number } und ihre { $runs } Läufe
    } von { $name } löschen?
actions-delete-runs-and-searches-question = { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    } und { $searches ->
        [one] 1 Toleranzsuche
       *[other] { $searches } Toleranzsuchen
    } aus dem Projekt löschen?
actions-delete-runs-button = { $count ->
        [one] { $count } Lauf löschen
       *[other] { $count } Läufe löschen
    }
actions-delete-searches-button = { $count } Toleranzsuchen löschen
actions-delete-search-button = Suche { $number } löschen

## Speichern und Exportieren

actions-dialog-save-airfoil = Angepasstes Profil speichern
actions-dialog-save-spline = Kontrollpunkte des Splines speichern
actions-dialog-save-splines = Splines der ausgewählten Läufe speichern
actions-dialog-save-project-as = Projekt speichern unter
actions-dialog-export-cad = CAD exportieren
actions-dialog-export-runs = Läufe als Parquet exportieren
actions-saved = { $path } gespeichert
actions-downloaded = { $path } heruntergeladen
actions-save-cancelled = Speichern abgebrochen
actions-could-not-save = { $name } konnte nicht gespeichert werden: { $reason }
# Die Datei gab es schon.
actions-could-not-save-unchanged = { $name } konnte nicht gespeichert werden: { $reason }. Die Datei auf dem Datenträger ist unverändert.
# Dort ist keine Datei.
actions-could-not-save-elsewhere = { $name } konnte nicht gespeichert werden: { $reason }. Das Projekt ist dort nicht gespeichert. Mit „Projekt speichern unter“ (Strg+Umschalt+S) einen anderen Ort wählen.
actions-settings-not-read = Die Einstellungen konnten nicht gelesen werden: { $reason }
actions-settings-not-written = Die Einstellungen konnten nicht gespeichert werden: { $reason }
actions-settings-put-aside = Die Einstellungen waren beschädigt und sind als { $name } beiseitegelegt
actions-no-fit-to-save = Kein angepasster Spline zum Speichern
actions-save-splines-title = Splines speichern
actions-skip-existing = Vorhandene überspringen
actions-spline-there = { $name } ist bereits in { $folder } vorhanden. Ersetzen?
# $left: wie viele der Dateien noch nicht vorhanden sind.
actions-spline-there-of-several = { $name } ist bereits in { $folder } vorhanden. Ersetzen oder überspringen und { $left ->
        [one] die andere
       *[other] die übrigen
    } speichern?
actions-splines-both-there = Beide Spline-Dateien sind bereits in { $folder } vorhanden. Ersetzen?
actions-splines-all-there = Alle { $count } Spline-Dateien sind bereits in { $folder } vorhanden. Ersetzen?
actions-splines-some-there = { $count } der { $total } Spline-Dateien sind bereits in { $folder } vorhanden. Ersetzen oder überspringen und { $left ->
        [one] die andere
       *[other] die übrigen
    } speichern?
actions-replace-named = { $name } ersetzen
actions-replace-file = Datei ersetzen
actions-replace-files = { $count ->
        [one] { $count } Datei ersetzen
       *[other] { $count } Dateien ersetzen
    }
actions-saving-splines = { $count ->
        [one] { $count } Spline wird in { $folder } gespeichert
       *[other] { $count } Splines werden in { $folder } gespeichert
    }
# Der Status nach dem Speichern von Splines und die Sätze, die ihm folgen.
actions-splines-saved = { $count ->
        [one] { $count } Spline
       *[other] { $count } Splines
    } in { $folder } gespeichert
actions-splines-skipped = { $count } bereits vorhandene übersprungen.
actions-splines-cancelled = Abgebrochen, { $count } nicht gespeichert.
actions-splines-failed = { $count } fehlgeschlagen: { $name }: { $reason }.
actions-export-cancelled = Export abgebrochen
actions-exported = { $path } exportiert
actions-could-not-export = { $name } konnte nicht exportiert werden: { $reason }
actions-no-runs-to-export = Keine Läufe zum Exportieren
actions-exporting = Die Läufe werden noch exportiert
actions-closing-after-export = Das Fenster schließt sich, sobald die Läufe exportiert sind
actions-exporting-runs = { $count ->
        [one] { $count } Lauf wird nach { $path } exportiert
       *[other] { $count } Läufe werden nach { $path } exportiert
    }
actions-exported-runs = { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufe
    } nach { $path } exportiert
actions-could-not-export-runs = Die Läufe konnten nicht exportiert werden: { $reason }
actions-export-runs-crashed = Die Läufe konnten nicht exportiert werden: Der Export ist fehlgeschlagen

## Projekte

actions-unsaved-changes = Ungespeicherte Änderungen
actions-save-changes-to = Änderungen an { $name } speichern? Nicht gespeicherte Änderungen gehen verloren.
actions-save-changes-unnamed = Änderungen am Projekt speichern? Nicht gespeicherte Änderungen gehen verloren.
actions-save-named = { $name } speichern
actions-save-project = Projekt speichern
actions-save-the-project = Projekt speichern
actions-dont-save = Nicht speichern
actions-save-unfinished = Speichern nicht abgeschlossen
actions-wait-question = Der Browser speichert das Projekt noch. Warten, bis es gespeichert ist? Geht es sofort weiter und schlägt das Speichern fehl, kann das Projekt verloren gehen.
actions-wait = Warten
actions-dont-wait = Nicht warten
actions-waiting-for-save = Es wird gewartet, bis das Projekt gespeichert ist
actions-close-cancelled = Schließen abgebrochen
actions-save-project-title = Projekt speichern
actions-convert-question = { $name } wurde mit einer älteren Version gespeichert. Beim Speichern wird es in Format 4 umgewandelt, das Versionen vor 0.4 nicht öffnen können.
actions-convert-named = { $name } umwandeln
actions-convert-project = Projekt umwandeln
actions-changed-question = { $name } wurde von einem anderen Fenster oder Programm geändert, seit es hier geöffnet oder zuletzt gespeichert wurde. Beim Ersetzen geht verloren, was dort gespeichert wurde.
actions-not-saved-changed = { $name } wurde nicht gespeichert: Ein anderes Fenster oder Programm hat es geändert, seit es hier geöffnet oder zuletzt gespeichert wurde
actions-save-as = Speichern unter...
actions-file-exists = { $name } ist bereits vorhanden. Ersetzen?
actions-saving = { $name } wird gespeichert

## Laufende Anpassungen (job.rs) und der Start der Seite (main.rs)

actions-fit-stopped = Die Berechnung wurde unerwartet beendet
actions-cancelled-before-first-step = vor dem ersten Schritt abgebrochen
actions-worker-did-not-start = Der Hintergrundprozess für die Anpassung ist nicht gestartet: { $error }
actions-worker-of-another-version = Seit dem Öffnen dieser Seite wurde eine andere Version der Anwendung veröffentlicht. Zum Anpassen das Projekt speichern und die Seite neu laden.
actions-could-not-start = Die Anwendung konnte nicht gestartet werden: { $error }
actions-crashed-title = Die Anwendung wurde beendet
actions-crashed = Ein Fehler hat die Anwendung beendet; nicht gespeicherte Änderungen sind verloren. Was geschehen ist, steht in { $path }.
actions-crashed-unwritten = Ein Fehler hat die Anwendung beendet; nicht gespeicherte Änderungen sind verloren.

## Läufe vergleichen (compare.rs)

actions-compared-run = Lauf { $number }
actions-compared-search = Suche { $number }
actions-compared-cancelled = { $name }, abgebrochen
# $kind: run oder search; $deviation: die maximale Abweichung, oder none.
actions-compared-tip =
    { $kind ->
        [search] Suche { $number }
       *[run] Lauf { $number }
    }: { $counts } Kontrollpunkte{ $deviation ->
        [none] . Zum Anzeigen klicken.
       *[other] , maximale Abweichung { $deviation }. Zum Anzeigen klicken.
    }
actions-compared-note = { $drawn } von { $total } ausgewählten Läufen dargestellt
# Nach dem Lauf in der Titelzeile.
actions-compared-with-some = , verglichen mit { $drawn } von { $total } ausgewählten Läufen
actions-compared-with = , verglichen mit { $names }
actions-compared-count = , { $count } verglichen
actions-drawn-nearest-run = Daneben dargestellt: { $names }, die { $count } Läufe, die im Laufprotokoll Lauf { $run } am nächsten stehen.
actions-drawn-first = Daneben dargestellt: { $names }, die ersten { $count } im Laufprotokoll.
actions-drawn-beside = Daneben dargestellt: { $names }.
actions-drawn-others =
    { $count ->
        [one] 1 ausgewählter Lauf gehört zu einem anderen Profil und wird nicht dargestellt.
       *[other] { $count } ausgewählte Läufe gehören zu anderen Profilen und werden nicht dargestellt.
    }
actions-stopped-comparing = Vergleich beendet
actions-selected-runs = { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufe
    }
actions-selected-searches = { $count ->
        [one] { $count } Suche
       *[other] { $count } Suchen
    }
actions-selected-airfoils = { $count ->
        [one] { $count } Profil
       *[other] { $count } Profile
    }
actions-selected = { $items } ausgewählt
# Die Teilsätze der Auswahlzeile des Berichts nach dem, was ausgewählt ist;
# $own: fit, run oder unselected (Lauf $run); $nearest: nearest, first oder none.
actions-plots-show-none = die Diagramme zeigen nichts davon
actions-plots-show-none-of-others = die Diagramme zeigen nichts davon, da sie zu anderen Profilen gehören
# Das Profil auf dem Blatt, ausgewählt, ohne angezeigten Lauf.
actions-plots-show-points =
    die Diagramme zeigen { $fitted ->
        [no] { $name }, noch nicht angepasst
       *[yes] { $name }
    }
actions-plots-show = die Diagramme zeigen { $names }
actions-plots-compare =
    die Diagramme vergleichen { $nearest ->
        [nearest] { $names }, die { $drawn } nächsten von { $total } im Laufprotokoll
        [first] { $names }, die ersten { $drawn } von { $total } im Laufprotokoll
       *[none] { $names }
    }
actions-plots-show-own-alone =
    die Diagramme zeigen nur { $own ->
        [fit] die Anpassung
        [unselected] Lauf { $run } (nicht ausgewählt)
       *[run] Lauf { $run }
    }
actions-plots-compare-own =
    die Diagramme vergleichen { $own ->
        [fit] die Anpassung
        [unselected] Lauf { $run } (nicht ausgewählt)
       *[run] Lauf { $run }
    } mit { $nearest ->
        [nearest] { $names }, den { $drawn } nächsten von { $total } im Laufprotokoll
        [first] { $names }, den ersten { $drawn } von { $total } im Laufprotokoll
       *[none] { $names }
    }
actions-plots-others = { $count ->
        [one] 1 aus einem anderen Profil wird nicht dargestellt
       *[other] { $count } aus anderen Profilen werden nicht dargestellt
    }

## Der Browser (web.rs, web/fs.js)

actions-web-cannot = Der Browser kann { $name } nicht ausführen
actions-web-open-failed = Die Datei konnte nicht geöffnet werden: { $reason }
actions-web-open-folder-failed = Der Ordner konnte nicht geöffnet werden: { $reason }
actions-web-choose-folder-failed = Der Ordner konnte nicht ausgewählt werden: { $reason }
actions-web-file-not-found = Datei nicht gefunden: { $name }
actions-web-cannot-save = Der Browser kann keine Dateien speichern
actions-web-file-not-taken = Der Browser hat die Datei nicht angenommen
actions-web-download-refused = Der Browser hat das Herunterladen verweigert
actions-web-no-window = Es gibt kein Browserfenster
actions-web-no-storage = Der Browser speichert für diese Seite keine Daten
actions-web-no-write-folder = Der Browser hat das Schreiben in den Ordner nicht erlaubt
actions-web-no-write-file = Der Browser hat das Schreiben von { $name } nicht erlaubt
actions-web-no-read-file = Der Browser hat das Lesen von { $name } nicht erlaubt
actions-web-clipboard-unread = Der Browser hat das Lesen der Zwischenablage nicht erlaubt. Zum Einfügen Strg+V drücken.
actions-web-no-clipboard = Der Browser gibt einer Seite die Zwischenablage nur über https
actions-web-left-empty = { $name } bleibt leer: Der Browser leert eine Datei, sobald sie als Speicherziel gewählt wird.
