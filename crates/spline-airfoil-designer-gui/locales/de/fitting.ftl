# SplineAirfoilDesigner: deutsche (de) Texte für Anpassen: Einstellungsspalte, Anpassungen, Variationen, Stapel, Toleranzsuchen, Fortschritt, Anpassungsbericht und seine Hinweise (Fluent).
#
# Jede Id in dieser Datei beginnt mit "fitting-"; Ids sind über alle
# .ftl-Dateien eindeutig (ein Test schlägt bei Wiederholung fehl).
# Textregeln wie in main.ftl.

## Statuszeile und Meldungsprotokoll (messages.rs)

# Was eine kopierte Meldung ist, in einer eigenen Zelle.
fitting-msg-problem = Problem
fitting-msg-error = Fehler
# Das Symbol des Meldungsprotokolls, für Bildschirmleser.
fitting-msg-messages = Meldungen
fitting-msg-errors-only = Nur Fehler
fitting-msg-copied = Meldungen kopiert

## Anpassungen, Parametervariationen und die Anpassung mehrerer Profile (fitting.rs)

# Die Frage vor dem Abbrechen: der Titel ist auch die Beschriftung der
# Schaltfläche, die abbricht.
fitting-cancel-search = Suche abbrechen
fitting-cancel-sweep = Parametervariation abbrechen
fitting-cancel-fitting = Anpassung abbrechen
fitting-cancel-search-question = Die Toleranzsuche hat { $count ->
        [one] { $count } Anpassung
       *[other] { $count } Anpassungen
    } vorgenommen. Abbrechen beendet die Suche; die bisherigen Anpassungen bleiben erhalten.
# Dasselbe, bevor eine Anpassung vorliegt.
fitting-cancel-search-none = Die Toleranzsuche hat noch keine Anpassung abgeschlossen. Abbrechen beendet die Suche.
fitting-cancel-sweep-question = { $done } von { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufen
    } { $done ->
        [one] ist
       *[other] sind
    } angepasst. Abbrechen beendet die Parametervariation; die bisher angepassten Läufe bleiben erhalten.
fitting-cancel-sweep-none = { $count ->
        [one] Der Lauf ist noch nicht angepasst.
       *[other] Keiner der { $count } Läufe ist bisher angepasst.
    } Abbrechen beendet die Parametervariation.
fitting-cancel-airfoil-runs-question = { $done } von { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufen
    } { $done ->
        [one] ist
       *[other] sind
    } angepasst. Abbrechen beendet den Rest; die bisher angepassten Läufe bleiben erhalten.
fitting-cancel-airfoil-runs-none = { $count ->
        [one] Der Lauf ist noch nicht angepasst.
       *[other] Keiner der { $count } Läufe ist bisher angepasst.
    } Abbrechen beendet den Vorgang.
fitting-cancel-airfoils-question = { $done } von { $count ->
        [one] { $count } Profil
       *[other] { $count } Profilen
    } { $done ->
        [one] ist
       *[other] sind
    } angepasst. Abbrechen beendet den Rest; die bisher angepassten Läufe bleiben erhalten.
fitting-cancel-airfoils-none = { $count ->
        [one] Das Profil ist noch nicht angepasst.
       *[other] Keines der { $count } Profile ist bisher angepasst.
    } Abbrechen beendet den Vorgang.

# Ohne leere Varianten: jede endet mit der Zeit.
fitting-fitted = { $name } angepasst: { $counts } Kontrollpunkte{ $metric ->
        [rms] , RMS-Abweichung { $deviation }{ $check ->
            [within] , innerhalb von { $tolerance }, in { $duration }
            [missed] , { $tolerance } verfehlt, in { $duration }
            [unconverged] , nicht konvergiert, in { $duration }
           *[none] , in { $duration }
        }
        [max] , maximale Abweichung { $deviation }{ $check ->
            [within] , innerhalb von { $tolerance }, in { $duration }
            [missed] , { $tolerance } verfehlt, in { $duration }
            [unconverged] , nicht konvergiert, in { $duration }
           *[none] , in { $duration }
        }
        [back] , läuft um { $deviation } auf sich selbst zurück, { $tolerance } verfehlt, in { $duration }
       *[none] { $check ->
            [within] , innerhalb von { $tolerance }, in { $duration }
            [missed] , { $tolerance } verfehlt, in { $duration }
            [unconverged] , nicht konvergiert, in { $duration }
           *[none] , in { $duration }
        }
    }
fitting-fit-cancelled-after = { $name } nach { $count ->
        [one] { $count } Auswertung
       *[other] { $count } Auswertungen
    } abgebrochen

fitting-settings-sections = „Abschnitte“ muss mindestens 1 sein
fitting-settings-tolerance = Die Toleranz muss größer als 0 sein. Einen Wert wie 1e-5 eingeben oder „Automatisch“ aktivieren.
fitting-settings-knot-spacing = „Knotenabstand“ muss zwischen 0 und { $most } der Abschnittslänge liegen
fitting-settings-degree = { $spec } erfordert mindestens Grad { $least }. Den Grad erhöhen oder { $lower } oder niedriger wählen.
fitting-settings-bezier = Ein Bézier-Abschnitt vom Grad { $degree } hat { $points } Kontrollpunkte, nicht { $count }
fitting-settings-other = Mit diesen Einstellungen ist keine Anpassung möglich: { $reason }
fitting-cut-too-few = { $name } hat { $points } Punkte, zu wenige für { $sections } Abschnitte. „Abschnitte“ auf höchstens { $most } verringern.
fitting-cut-too-few-side = { $name } hat auf einer Seite der Vorderkante zu wenige Punkte für { $sections } Abschnitte. „Abschnitte“ auf höchstens { $most } verringern.
fitting-cut-failed = { $name } lässt sich nicht in seine Abschnitte aufteilen: { $reason }

fitting-combo-degree = Grad { $value }
fitting-combo-control-points = { $value } Kontrollpunkte
fitting-combo-sections = { $value ->
        [one] { $value } Abschnitt
       *[other] { $value } Abschnitte
    }
fitting-combo-smoothing = Glättung { $value }

fitting-over-degree = Grad
fitting-over-control-points = Kontrollpunkte
fitting-over-sections = Abschnitte
fitting-over-smoothing = Glättung

fitting-axis-degree = Grad
fitting-axis-control-points = Kontrollpunkte
fitting-axis-sections = Abschnitte
fitting-axis-smoothing = Glättung
fitting-axis-max-deviation = Maximale Abweichung
fitting-axis-rms-deviation = RMS-Abweichung

fitting-failures-listed = Das Meldungsprotokoll führt sie auf.
fitting-failures-gone = Das Meldungsprotokoll enthält sie nicht mehr.
fitting-failures-last = Das Meldungsprotokoll führt die letzten { $count } auf.

fitting-open-airfoil-first = Ein Profil öffnen, um es anzupassen (Strg+O)
fitting-start-count = { $name } wird angepasst: { $counts } Kontrollpunkte, Grad { $degree }, Stetigkeit { $mode }
fitting-start-tolerance = { $name } wird auf Toleranz { $tolerance } angepasst, Grad { $degree }, Stetigkeit { $mode }
# The same for one section, which has no junction to join.
fitting-start-count-one = { $name } wird angepasst: { $counts } Kontrollpunkte, Grad { $degree }
fitting-start-tolerance-one = { $name } wird auf Toleranz { $tolerance } angepasst, Grad { $degree }
fitting-cancelled-before-step = { $name } vor dem ersten Schritt abgebrochen
fitting-fit-failed = Die Anpassung ist fehlgeschlagen: { $reason }
fitting-kept-search = { $text }. Das Projekt behält die bereits abgeschlossene Suche mit diesen Einstellungen.
fitting-kept-run = { $text }. Das Projekt behält den bereits abgeschlossenen Lauf mit diesen Einstellungen.
fitting-not-kept = { $text }, aber das Projekt konnte die Anpassung nicht übernehmen: { $reason }
fitting-step-failed = { $what }: { $reason }
fitting-airfoil-step = { $name }, { $combo }

fitting-sweep-start = { $name } wird in { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufen
    } angepasst (variiert: { $axes })
fitting-several-missed = { $of ->
        [runs] { $count ->
            [one] { $count } Lauf verfehlte
           *[other] { $count } Läufe verfehlten
        }
       *[fits] { $count ->
            [one] { $count } verfehlte
           *[other] { $count } verfehlten
        }
    } die Toleranz
fitting-several-unconverged = { $of ->
        [runs] { $count ->
            [one] { $count } Lauf konvergierte
           *[other] { $count } Läufe konvergierten
        }
       *[fits] { $count ->
            [one] { $count } konvergierte
           *[other] { $count } konvergierten
        }
    } nicht
fitting-sweep-cancelled-best = Parametervariation nach { $count ->
        [one] { $count } abgeschlossenem Lauf
       *[other] { $count } abgeschlossenen Läufen
    } in { $duration } abgebrochen{ $shortfalls }. Kleinste RMS-Abweichung { $rms } ({ $combo }).
fitting-sweep-done-best = { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufe
    } in { $duration } angepasst{ $shortfalls }. Kleinste RMS-Abweichung { $rms } ({ $combo }), jetzt in den Anpassungseinstellungen.
fitting-sweep-cancelled-none = Parametervariation abgebrochen, bevor eine Anpassung abgeschlossen war
fitting-sweep-none = Keine Anpassung der Parametervariation ist gelungen
fitting-sweep-left-out = { $count ->
        [one] { $count } Kombination wurde
       *[other] { $count } Kombinationen wurden
    } ausgelassen, weil die Kontrollpunkte für Grad und Übergänge nicht ausreichen oder der Grad für die Stetigkeit zu niedrig ist.
# The tooltips of the plan's marks in the runs chart; $setting is the setting
# along x ("Grad") and $value its value there.
fitting-plan-to-come = { $setting } { $value }: noch { $what ->
        [searches] { $count ->
            [one] { $count } Toleranzsuche
           *[other] { $count } Toleranzsuchen
        }
       *[fits] { $count ->
            [one] { $count } Anpassung
           *[other] { $count } Anpassungen
        }
    }
fitting-plan-made = { $setting } { $value }: { $what ->
        [searches] { $count ->
            [one] { $count } Toleranzsuche
           *[other] { $count } Toleranzsuchen
        }
       *[fits] { $count ->
            [one] { $count } Anpassung
           *[other] { $count } Anpassungen
        }
    } ausgeführt
fitting-plan-left-out = { $setting } { $value }: ausgelassen, { $why ->
        [degree] zu niedriger Grad für die Stetigkeit
        [count] zu wenige Kontrollpunkte
       *[either] zu wenige Kontrollpunkte oder zu niedriger Grad für die Stetigkeit
    }
fitting-sweep-failed = { $count ->
        [one] { $count } Anpassung ist
       *[other] { $count } Anpassungen sind
    } fehlgeschlagen.
fitting-sweep-too-many = Die Parametervariation hat mehr als { $most } Kombinationen: ihren Bereich verkleinern
fitting-sweep-too-few = Keine Kombination der Parametervariation hat genug Kontrollpunkte für ihren Grad und ihre Übergänge und zugleich einen Grad, der für ihre Stetigkeit hoch genug ist

fitting-one-airfoil = Das Projekt enthält ein Profil
fitting-one-besides-mixes = Das Projekt enthält neben seinen Mischungen ein Profil
fitting-only-mixes = Das Projekt enthält nur Mischungen
fitting-select-first = Zuerst Läufe oder Profile im Laufprotokoll auswählen
fitting-fit-all = &Alle Profile anpassen
fitting-fit-all-count = &Alle { $count } Profile anpassen
fitting-fit-selected = Die aus&gewählten Profile anpassen
fitting-fit-selected-one = Das aus&gewählte Profil anpassen
fitting-fit-selected-count = Die { $count } aus&gewählten Profile anpassen
fitting-airfoil-progress = [{ $place }/{ $total }] { $name } wird angepasst...
fitting-airfoils-failed = ({ $count } fehlgeschlagen)
fitting-airfoils-cancelled = Nach { $duration } abgebrochen: { $done } von { $count ->
        [one] { $count } Profil
       *[other] { $count } Profilen
    } angepasst{ $shortfalls }{ $failed }
fitting-airfoils-done = { $count ->
        [one] { $count } Profil
       *[other] { $count } Profile
    } in { $duration } angepasst{ $shortfalls }{ $failed }

## Hinweise der Regeln unter einem Einstellungsfeld (settings.rs)

fitting-note-raised = Für { $cause } auf { $value } erhöht
fitting-note-lowered = Für { $cause } auf { $value } gesenkt
fitting-note-raised-end = Endwert der Parametervariation für { $cause } auf { $value } erhöht
fitting-note-lowered-end = Endwert der Parametervariation für { $cause } auf { $value } gesenkt
fitting-cause-control-points = { $count ->
        [one] { $count } Kontrollpunkt
       *[other] { $count } Kontrollpunkte
    }
fitting-cause-sections = { $count ->
        [one] { $count } Abschnitt
       *[other] { $count } Abschnitte
    }
fitting-cause-junction-chain = die Übergangskette
fitting-cause-these-settings = diese Einstellungen

## Achsenlisten des Laufdiagramms (runs.rs)

fitting-group-results = Ergebnisse
fitting-group-fairness = Strakqualität
fitting-group-junctions = Übergänge
fitting-group-curve = Kurve
fitting-group-method = Verfahren
fitting-group-identity = Zuordnung
fitting-sorted = Sortiert

## Updates (update.rs)

fitting-update-download-install = Herunterladen und installieren
fitting-update-download-open = Herunterladen und öffnen
fitting-update-download = Herunterladen
fitting-update-not-a-release = Die Antwort beschreibt keine Version ({ $error })
fitting-update-no-release-named = Die Antwort nennt keine Version
fitting-update-tool-failed = { $code ->
        [none] { $tool } wurde vorzeitig beendet
       *[other] { $tool } wurde mit Code { $code } beendet
    }
fitting-update-no-tool = Weder curl noch wget ist installiert
fitting-update-not-text = Die Antwort ist kein Text
fitting-update-ended-early = Die Prüfung endete vorzeitig
fitting-update-no-folder = Es gibt keinen Ordner, in den heruntergeladen werden kann
fitting-update-bytes = { $arrived } von { $size } Bytes empfangen
fitting-update-checking = Suche nach Updates
fitting-update-available = { $name } { $version } ist verfügbar
fitting-update-latest = { $name } { $version } ist die neueste Version
fitting-update-check-failed = Die Suche nach Updates ist fehlgeschlagen: { $reason }
fitting-update-start-failed = Das Herunterladen konnte nicht gestartet werden: { $reason }. Erneut versuchen oder die Datei von der Release-Seite herunterladen.
fitting-update-page-opened = Release-Seite im Browser geöffnet
fitting-update-page-failed = Die Release-Seite ließ sich nicht öffnen: { $reason }. Die Adresse lautet { $address }.
fitting-update-open-failed = { $path } heruntergeladen, die Datei ließ sich aber nicht öffnen: { $reason }
fitting-update-installing = { $name } { $version } wird installiert: Das Programm wird dazu beendet
fitting-update-not-installed = Update nicht installiert: Das Installationsprogramm liegt unter { $path }
fitting-update-opened = { $path } geöffnet
fitting-update-downloaded = { $path } heruntergeladen
