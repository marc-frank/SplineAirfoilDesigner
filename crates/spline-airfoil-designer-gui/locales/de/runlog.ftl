# SplineAirfoilDesigner: deutsche (de) Texte für das Projekt und sein Laufprotokoll: Spalten und ihre Tooltips, Filter, Ansichten, Laufdiagramm, Kopfzeilen beim Kopieren, Löschen und Wiederherstellen von Läufen (Fluent).
#
# Jede Id in dieser Datei beginnt mit "runlog-"; Ids sind über alle
# .ftl-Dateien eindeutig (ein Test schlägt bei Wiederholung fehl).
# Textregeln wie in main.ftl.

## Das Projekt (explorer.rs)

runlog-unsaved-project = Ungespeichertes Projekt
runlog-no-project = Kein Projekt
# Die zweite Zeile zum Projektnamen in der oberen Zeile des
# Laufprotokolls (sein Tooltip): was das Projekt enthält.
runlog-project-counts = { $airfoils } { $airfoils ->
        [one] Profil
       *[other] Profile
    }, { $runs } { $runs ->
        [one] Lauf
       *[other] Läufe
    }
runlog-project-counts-searches = { $airfoils } { $airfoils ->
        [one] Profil
       *[other] Profile
    }, { $runs } { $runs ->
        [one] Lauf
       *[other] Läufe
    }, { $searches } { $searches ->
        [one] Toleranzsuche
       *[other] Toleranzsuchen
    }
# Die Zeile einer Toleranzsuche, in der Spalte „Lauf“.
runlog-search-name = Suche { $search }

## Läufe löschen und wiederherstellen

# Was Bearbeiten > Wiederherstellen zurückholt.
runlog-restored-words-airfoil = gelöschtes Profil { $name }
runlog-restored-words-runs = { $runs ->
        [one] { $runs } gelöschten Lauf
       *[other] { $runs } gelöschte Läufe
    }
# Dasselbe als Menüeintrag, mit Zugriffstaste.
runlog-restore-airfoil-menu = &Gelöschtes Profil { $name } wiederherstellen
runlog-restore-runs-menu = { $runs ->
        [one] { $runs } &gelöschten Lauf wiederherstellen
       *[other] { $runs } &gelöschte Läufe wiederherstellen
    }
# Was das Entfernen von Profilen mitnimmt, im Akkusativ innerhalb eines
# Satzes ($what ist der Name des Profils oder runlog-removal-airfoils).
runlog-removal-airfoils = { $airfoils } Profile
runlog-removal-own-one = { $what } und { $runs ->
        [one] seinen Lauf
       *[other] seine { $runs } Läufe
    }
runlog-removal-own-many = { $what } und { $runs ->
        [one] ihren Lauf
       *[other] ihre { $runs } Läufe
    }
runlog-removal-other-runs = { $runs ->
        [one] { $runs } weiteren Lauf
       *[other] { $runs } weitere Läufe
    }
runlog-removal-other-searches = { $searches ->
        [one] { $searches } Toleranzsuche
       *[other] { $searches } Toleranzsuchen
    }
runlog-removal-and-others = { $what } sowie { $others }
runlog-remove-prompt = { $what } aus dem Projekt entfernen? Bearbeiten > Gelöschte Läufe wiederherstellen macht das rückgängig.
runlog-delete-prompt = { $question } Bearbeiten > Gelöschte Läufe wiederherstellen macht das rückgängig.
# Zeilen von Profilen löschen: nur ihre Läufe, oder die Profile mit?
runlog-question-unfitted-one = { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    } löschen und { $name } behalten oder { $name } ebenfalls aus dem Projekt entfernen?
runlog-question-unfitted-many = { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    } löschen und die { $airfoils } Profile behalten oder die { $airfoils } Profile ebenfalls aus dem Projekt entfernen?
runlog-question-one = { $hidden ->
        [0] { $own ->
            [one] Den Lauf
           *[other] Die { $own } Läufe
        } von { $name } löschen und das Profil behalten oder { $name } mit seinen Läufen aus dem Projekt entfernen?
       *[other] { $own ->
            [one] Den Lauf von { $name }, der zu den Filtern passt,
           *[other] Die { $own } Läufe von { $name }, die zu den Filtern passen,
        } löschen und das Profil behalten oder { $name } mit allen seinen Läufen aus dem Projekt entfernen?
    }
runlog-question-many = { $hidden ->
        [0] { $own ->
            [one] Den Lauf
           *[other] Die { $own } Läufe
        } der { $airfoils } Profile löschen und die Profile behalten oder die { $airfoils } Profile mit ihren Läufen aus dem Projekt entfernen?
       *[other] { $own ->
            [one] Den Lauf der { $airfoils } Profile, der zu den Filtern passt,
           *[other] Die { $own } Läufe der { $airfoils } Profile, die zu den Filtern passen,
        } löschen und die Profile behalten oder die { $airfoils } Profile mit allen ihren Läufen aus dem Projekt entfernen?
    }
runlog-either-runs = { $runs ->
        [one] { $runs } weiterer Lauf wird
       *[other] { $runs } weitere Läufe werden
    } in beiden Fällen gelöscht.
runlog-either-searches = { $searches ->
        [one] { $searches } Toleranzsuche wird
       *[other] { $searches } Toleranzsuchen werden
    } in beiden Fällen gelöscht.
runlog-either-both = { $runs ->
        [one] { $runs } weiterer Lauf
       *[other] { $runs } weitere Läufe
    } und { $searches ->
        [one] { $searches } Toleranzsuche
       *[other] { $searches } Toleranzsuchen
    } werden in beiden Fällen gelöscht.
runlog-removed = { $what } aus dem Projekt entfernt. Bearbeiten > Gelöschte Läufe wiederherstellen macht das rückgängig.
runlog-deleted-runs = { $runs } Läufe gelöscht. Bearbeiten > Gelöschte Läufe wiederherstellen macht das rückgängig.
# Ein Lauf oder eine Suche mit ihren Läufen, mit Nummer und Name des Profils.
runlog-deleted-run = Lauf { $number } von { $name } gelöscht. Bearbeiten > Gelöschte Läufe wiederherstellen macht das rückgängig.
runlog-deleted-search = { $runs ->
        [0] Suche { $number }
        [one] Suche { $number } und ihr Lauf { $run }
       *[other] Suche { $number } und ihre { $runs } Läufe
    } von { $name } gelöscht. Bearbeiten > Gelöschte Läufe wiederherstellen macht das rückgängig.
runlog-deleted-runs-searches = { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    } und { $searches ->
        [one] { $searches } Toleranzsuche
       *[other] { $searches } Toleranzsuchen
    } gelöscht. Bearbeiten > Gelöschte Läufe wiederherstellen macht das rückgängig.
runlog-restored-airfoil = { $runs ->
        [one] { $name } und seinen Lauf wiederhergestellt
       *[other] { $name } und seine { $runs } Läufe wiederhergestellt
    }
# Nach der Zeile darüber ($status), wo die Namen gespeicherter Mischungen vergeben waren: die Namen, die sie jetzt haben.
runlog-restored-renamed = { $status }. Umbenannt in { $names }, da { $count ->
        [one] ein anderes Profil den alten Namen hat
       *[other] andere Profile die alten Namen haben
    }
runlog-restored-runs = { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    } wiederhergestellt

## Läufe laden und anzeigen

runlog-cancel-to-show-airfoil = Die Anpassung abbrechen (Esc), um ein anderes Profil anzuzeigen
runlog-cancel-to-show-run = Die Anpassung abbrechen (Esc), um einen anderen Lauf anzuzeigen
runlog-applied-search = Einstellungen von Suche { $search } übernommen (Toleranz { $tolerance }, ab { $count ->
        [one] { $count } Kontrollpunkt
       *[other] { $count } Kontrollpunkten
    }, Grad { $degree }, { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitte
    })
runlog-applied-run = Einstellungen von Lauf { $run } übernommen ({ $optimizer }, Grad { $degree }, { $count ->
        [one] { $count } Kontrollpunkt
       *[other] { $count } Kontrollpunkte
    }, { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitte
    })
runlog-select-run-to-load = Einen einzelnen Lauf im Laufprotokoll auswählen, um seine Einstellungen zu laden

## Die Angaben einer Toleranzsuche in der Gruppe „Suche“ des Berichts

runlog-info-target = Kriterium
runlog-info-start-count = Startanzahl
runlog-info-result = Ergebnis
runlog-result-cancelled = abgebrochen
runlog-result-within = innerhalb der Toleranz
runlog-result-not-reached = Toleranz nicht erreicht

## Die Registerkarte „Punkte“ des Berichts

runlog-point-head = Punkt
runlog-points-about = { $name }: { $count ->
        [one] { $count } Punkt
       *[other] { $count } Punkte
    }
# Wovon die Punkte oder Kontrollpunkte sind ($about: die Zeile darüber oder
# die der Kontrollpunkte), wenn sie ausgerichtet angezeigt werden. $to: data oder curve.
runlog-points-aligned = { $about }, an { $to ->
        [curve] seiner Kurve
       *[data] seinen Daten
    } ausgerichtet
runlog-points-hint = Ein Profil öffnen oder erstellen, um seine Koordinaten zu sehen
runlog-points-section = Abschnitt { $section }
runlog-control-points-about = { $name }: Grad { $degree }, { $counts } Kontrollpunkte
runlog-control-points-hint = Das Profil anpassen, um die Kontrollpunkte seiner Kurve zu sehen
runlog-control-points-fitting = Die Kontrollpunkte erscheinen, sobald die Anpassung fertig ist
runlog-points-data-tip = Die Punkte des Profils, wie sie angezeigt werden
runlog-points-control-tip = Die Kontrollpunkte der angezeigten Kurve
runlog-copied-points = { $count ->
        [one] { $count } Punkt kopiert
       *[other] { $count } Punkte kopiert
    }
runlog-copied-control-points = { $count ->
        [one] { $count } Kontrollpunkt kopiert
       *[other] { $count } Kontrollpunkte kopiert
    }
runlog-copy-points-failed = Die Punkte konnten nicht kopiert werden: { $reason }
runlog-copy-control-points-failed = Die Kontrollpunkte konnten nicht kopiert werden: { $reason }
runlog-copied-values = { $count ->
        [one] { $count } Wert kopiert
       *[other] { $count } Werte kopiert
    }

## Das Laufdiagramm

runlog-runs-sorted-by = Läufe sortiert nach { $column }
# Der Tooltip eines Punkts: $counts wie die Seitenleiste sie schreibt
# („2 × 30“), $quantity die Spalte der y-Achse, $value ihr Wert.
runlog-chart-point = Lauf { $run }: { $counts } Kontrollpunkte, { $quantity } { $value }
runlog-chart-point-cancelled = Lauf { $run }, abgebrochen: { $counts } Kontrollpunkte, { $quantity } { $value }
runlog-chart-point-search-cancelled = Lauf { $run } einer abgebrochenen Suche: { $counts } Kontrollpunkte, { $quantity } { $value }
# „Diagramm [y] über [x]“, mit je einer Auswahlliste; während einer
# Parametervariation folgt runlog-chart-the-sweep.
runlog-chart-plot = Diagramm
runlog-chart-against = über
runlog-chart-the-sweep = : die Parametervariation
runlog-y-axis = y-Achse
runlog-x-axis = x-Achse
runlog-chart-y-tip = Die Spalte, die für jeden Lauf auf der y-Achse aufgetragen wird
runlog-chart-x-tip =
    Die Spalte, entlang der die Läufe aufgetragen werden, oder „Sortiert“: die Läufe nacheinander, in der Reihenfolge ihrer y-Werte.
    Angezeigt werden nur die Läufe, die zum Filter des Laufprotokolls passen.
runlog-sweep-chart-tip = Das Diagramm folgt der Parametervariation und kehrt nach ihrem Ende zu den gewählten Spalten zurück
runlog-no-run-in-box = Kein Lauf liegt im Rahmen: Die Auswahl bleibt erhalten
runlog-selected-rows = { $rows } ausgewählt

## Das leere Laufprotokoll

runlog-no-project-hint = Hier wird jede Anpassung als Lauf festgehalten, um sie zu vergleichen, erneut zu laden und als Projekt zu speichern.
runlog-no-match-hint = Kein Lauf passt zu diesen Filtern.
runlog-no-airfoil-match-hint = Kein Profil passt zu diesen Filtern.
runlog-chart-empty-hint = Jeder Lauf erscheint hier als Punkt. Das Profil anpassen, um den ersten darzustellen.
runlog-chart-no-values = Keiner dieser Läufe hat einen Wert auf beiden Achsen.
runlog-fit-to-see-run = { $name } anpassen (Strg+Eingabe), dann erscheint sein Lauf hier.
runlog-clear-all-filters = Alle Filter entfernen

## Zeilen, wie Statusmeldungen sie zählen („3 Läufe“, „2 Läufe und 1 Suche“)

runlog-rows-runs = { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufe
    }
runlog-rows-airfoils = { $count ->
        [one] { $count } Profil
       *[other] { $count } Profile
    }
runlog-rows-searches = { $count ->
        [one] { $count } Suche
       *[other] { $count } Suchen
    }
# Dasselbe im Dativ („in 3 Profilen“).
runlog-rows-runs-in = { $count ->
        [one] { $count } Lauf
       *[other] { $count } Läufen
    }
runlog-rows-airfoils-in = { $count ->
        [one] { $count } Profil
       *[other] { $count } Profilen
    }
runlog-rows-searches-in = { $count ->
        [one] { $count } Suche
       *[other] { $count } Suchen
    }
runlog-copied-rows = { $rows } kopiert
# Die Zeile eines Profils, in der Spalte „Lauf“.
runlog-not-fitted = nicht angepasst

## Die runde Schaltfläche am Fuß der Läufe ($rows: runlog-rows-*-in)

runlog-follow-tip = Den neuesten Lauf anzeigen und neu hinzukommenden Läufen folgen
runlog-new-runs-below = { $count ->
        [one] { $count } neuer Lauf weiter unten. Strg+Ende zeigt ihn an
       *[other] { $count } neue Läufe weiter unten. Strg+Ende zeigt sie an
    }
runlog-new-runs-right = { $count ->
        [one] { $count } neuer Lauf weiter rechts. Strg+Ende zeigt ihn an
       *[other] { $count } neue Läufe weiter rechts. Strg+Ende zeigt sie an
    }
runlog-new-runs-below-in = { $count ->
        [one] { $count } neuer Lauf weiter unten, in { $rows }. Strg+Ende zeigt ihn an
       *[other] { $count } neue Läufe weiter unten, in { $rows }. Strg+Ende zeigt sie an
    }
runlog-new-runs-right-in = { $count ->
        [one] { $count } neuer Lauf weiter rechts, in { $rows }. Strg+Ende zeigt ihn an
       *[other] { $count } neue Läufe weiter rechts, in { $rows }. Strg+Ende zeigt sie an
    }
runlog-new-runs-below-some-in = { $count ->
        [one] { $count } neuer Lauf weiter unten, davon { $inside } in { $rows }. Strg+Ende zeigt ihn an
       *[other] { $count } neue Läufe weiter unten, davon { $inside } in { $rows }. Strg+Ende zeigt sie an
    }
runlog-new-runs-right-some-in = { $count ->
        [one] { $count } neuer Lauf weiter rechts, davon { $inside } in { $rows }. Strg+Ende zeigt ihn an
       *[other] { $count } neue Läufe weiter rechts, davon { $inside } in { $rows }. Strg+Ende zeigt sie an
    }

## F8: die auffälligen Läufe

runlog-no-attention = Keine auffälligen Läufe
runlog-no-other-attention = Keine weiteren auffälligen Läufe
runlog-search-missed = Suche { $search } hat ihre Toleranz nicht erreicht
runlog-search-attention = Suche { $search } ist auffällig
runlog-run-missed = Lauf { $run } hat seine Toleranz verfehlt
runlog-run-not-converged = Lauf { $run } ist nicht konvergiert
runlog-run-failed = Lauf { $run } ist fehlgeschlagen
runlog-run-attention = Lauf { $run } ist auffällig
runlog-airfoil-attention = Der beste Lauf des Profils ist auffällig
# $what: einer der Texte oben; $number seine Stelle unter ihnen.
runlog-attention-place = { $what }: { $number } von { $total ->
        [one] { $total } auffälligen Eintrag
       *[other] { $total } auffälligen Einträgen
    }

## Die obere Zeile des Laufprotokolls

# Die Anzahl der Läufe, und was ihr nach einem Komma folgt.
runlog-count-runs = { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    }
runlog-count-shown-runs = { $shown } von { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufen
    }
runlog-count-airfoils-runs = { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profile
    }, { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    }
runlog-count-shown-airfoils-runs = { $shown } von { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profilen
    }, { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    }
# Die Zeilen, zu denen F8 springt.
runlog-count-attention = { $count } auffällig
runlog-count-selected = { $count } ausgewählt
# Der Tooltip der Anzahl, je ein Satz.
runlog-count-tip-airfoils = { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profile
    } aufgeführt, nach Profil gruppiert.
runlog-count-tip-shown-airfoils = { $shown } von { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profilen
    } aufgeführt, nach Profil gruppiert.
runlog-count-tip-passed = { $passed } von { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufen
    } im Projekt { $passed ->
        [one] passt
       *[other] passen
    } zu den Filtern.
runlog-count-tip-runs = { $runs ->
        [one] { $runs } Lauf
       *[other] { $runs } Läufe
    } im Projekt.
# $kinds: die zutreffenden der Texte darunter, mit Kommas dazwischen.
runlog-count-tip-attention = { $count ->
        [one] { $count } Zeile ist auffällig
       *[other] { $count } Zeilen sind auffällig
    }: { $kinds }. F8 springt zur nächsten.
runlog-count-kind-missed = { $count ->
        [one] { $count } hat ihre Toleranz verfehlt
       *[other] { $count } haben ihre Toleranz verfehlt
    }
runlog-count-kind-not-converged = { $count ->
        [one] { $count } ist nicht konvergiert
       *[other] { $count } sind nicht konvergiert
    }
runlog-count-kind-failed = { $count ->
        [one] { $count } ist fehlgeschlagen
       *[other] { $count } sind fehlgeschlagen
    }
runlog-count-tip-selected = { $count ->
        [one] { $count } Zeile ist ausgewählt.
       *[other] { $count } Zeilen sind ausgewählt.
    }
runlog-delete = Löschen
runlog-load-settings = Einstellungen laden
runlog-log-view = Ansicht des Laufprotokolls
runlog-filter-hint = Läufe filtern: Wörter oder ein Vergleich wie >1e-5 (RMS-Abweichung)
runlog-invert = Umkehren
runlog-invert-tip = Filter umkehren: die Läufe anzeigen, auf die er nicht passt
# Die Filterbegriffe.
runlog-token-not = Nicht
runlog-token-more = { $count } weitere
runlog-token-not-tip = Zeigt die Läufe, auf die die Filter nicht passen
runlog-token-column-tip = Filter dieser Spalte: zum Öffnen klicken
runlog-token-comparison-tip = Ein Vergleich ohne Spalte prüft die RMS-Abweichung: zum Bearbeiten klicken
runlog-token-none = { $column }: keine
runlog-token-values = { $column }: { $values }
runlog-token-not-values = { $column }: nicht { $values }
runlog-token-some-values = { $column }: { $kept } von { $all } Werten

## Die Zeilen und die Spaltenansicht

runlog-not-used = Nicht verwendet
runlog-not-used-tip = Von diesem Lauf nicht verwendet
# Der Tooltip eines Pfeils; $key die Taste, die dasselbe tut.
runlog-hide-search-runs = Läufe dieser Suche ausblenden ({ $key }), mit Strg die aller Suchen
runlog-show-search-runs = Läufe dieser Suche einblenden ({ $key }), mit Strg die aller Suchen
runlog-hide-airfoil-runs = Läufe dieses Profils ausblenden ({ $key }), mit Strg die aller Profile
runlog-show-airfoil-runs = Läufe dieses Profils einblenden ({ $key }), mit Strg die aller Profile
# Der Pfeil im Kopf der Laufspalte.
runlog-open-all-airfoils = Alle Profile aufklappen
runlog-close-all-airfoils = Alle Profile zuklappen
# Das Menü eines Pfeils (Rechtsklick), mit den beiden oben; dann warum nicht.
runlog-open-all-searches = Alle Suchen aufklappen
runlog-close-all-searches = Alle Suchen zuklappen
runlog-all-open = Es sind schon alle aufgeklappt
runlog-all-closed = Es sind schon alle zugeklappt
runlog-only-differences = Nur Unterschiede
runlog-only-differences-tip = Zeilen ausblenden, die für alle angezeigten Läufe gleich sind
runlog-no-differences = Diese Läufe unterscheiden sich in den angezeigten Spalten nicht.
# Das Kontextmenü einer Zeile (Rechtsklick auf einen Lauf).
runlog-menu-load-settings = Einstellungen laden
runlog-menu-compare-run = Mit Lauf { $run } vergleichen
runlog-menu-compare-search = Mit Suche { $search } vergleichen
runlog-menu-align = Ausrichten
runlog-menu-copy = Kopieren
runlog-menu-delete = Löschen...
runlog-menu-unfitted = Das Profil hat keinen Lauf, aus dem sich Einstellungen laden lassen
# Das Kontextmenü eines Spaltenkopfs.
runlog-plot-as-x = Auf der &x-Achse auftragen
runlog-plot-as-y = Auf der &y-Achse auftragen
runlog-filter-column = Diese Spalte &filtern...
# Ein Spaltenkopf für Bildschirmleser: „Gefilterte Spalte Grad, aufsteigend sortiert“.
runlog-head-name = { $filtered ->
        [yes] Gefilterte Spalte
       *[no] Spalte
    } { $sort ->
        [up] { $column }, aufsteigend sortiert
        [down] { $column }, absteigend sortiert
       *[none] { $column }
    }
# Die Ecke der Spaltenansicht: „Nach Lauf sortieren“, in der Liste der Mischungen „Nach Nummer sortieren“.
runlog-sort-by = &Nach { $column } sortieren
runlog-hide-column = Diese Spalte aus&blenden
runlog-shown-columns-again = Über das Menü „Angezeigte Spalten“ darunter lässt sie sich wieder einblenden

## Der Filter einer Spalte (ihre Auswahlliste)

runlog-clear-filter = Filter entfernen
runlog-clear-column-filter-tip = Filter dieser Spalte entfernen
runlog-sort-descending = Absteigend sortieren
runlog-sort-ascending = Aufsteigend sortieren
runlog-condition = Bedingung
runlog-condition-examples = zum Beispiel >1e-5, <=12, =5 oder !=3
runlog-keep-matching = Passende behalten
runlog-keep-matching-tip = Die Werte abwählen, auf die die Bedingung nicht zutrifft (Eingabe)
runlog-add-matching = Passende hinzufügen
runlog-add-matching-tip = Die Werte auswählen, auf die die Bedingung zutrifft (Umschalt+Eingabe)
runlog-all-values = Alle Werte
