# SplineAirfoilDesigner: deutsche (de) Texte der Ansicht „Mischung“: die Reiter und Menüeinträge des Modus, die Mischspalte mit dem Diagramm der Gewichte, das Blatt mit dem Profil der Mischung über der Liste der Mischungen, die Liste „Profil hinzufügen“ (Fluent).
#
# Jede Id in dieser Datei beginnt mit "mixing-"; Ids sind über alle
# .ftl-Dateien eindeutig (ein Test schlägt bei Wiederholung fehl).
# Textregeln wie in main.ftl.

## Der Modus: die Reiter im Kopf der linken Spalte, Ansicht > Anpassung und Mischung

mixing-mode-fitting = Anpassung
mixing-mode-mixing = Mischung
mixing-menu-fitting = A&npassung
mixing-menu-mixing = &Mischung

## Die Mischspalte (mixing.rs)

# Die Zustandszeile unter den Reitern ($airfoils: die gemischten Profile).
mixing-state =
    { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profile
    }, Grad { $degree }, { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitte, { mixing-group-continuity }
    }
mixing-state-empty = Keine Profile gewählt
mixing-state-no-fits = Noch keine Anpassungen zum Mischen
mixing-label-mix = Mischung
mixing-label-weights = Gewichte
# Eine Gruppe mischbarer Anpassungen in der Auswahl „Splinegruppe“.
mixing-group =
    Grad { $degree }, { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitte, { mixing-group-continuity }
    }
# Wie viele Profile eine Anpassung der Gruppe haben, neben ihr in der Liste der Auswahl.
mixing-group-airfoils =
    { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profile
    }
# Die Stetigkeit einer Gruppe mit mehreren Abschnitten, wie ein Eintrag der Liste sie nennt und im Satz ($continuity: C3 und Ähnliches, oder „any“ für jede).
mixing-group-continuity =
    { $continuity ->
        [any] beliebig
       *[other] { $continuity }
    }
mixing-group-joined =
    { $continuity ->
        [any] beliebiger Stetigkeit
       *[other] Stetigkeit { $continuity }
    }
mixing-group-name = Splinegruppe
mixing-group-tip = Grad, Anzahl der Abschnitte und Stetigkeit, die die gemischten Anpassungen teilen (beliebig: die jeweils eigene). Anpassungen einer Gruppe lassen sich unabhängig von ihren Knoten mischen
mixing-group-none = Noch keine Anpassungen
mixing-fact-tangent-angle = Größter Tangentenwinkel
mixing-fact-curvature-jump = Größtes Δκ
mixing-facts-none = Zwei Profile mit einer Anpassung der Gruppe hinzufügen, um ihre Mischung zu messen
mixing-add-to-project = Zum Projekt hinzufügen
mixing-add-to-project-tip = Die Mischung als Profil des Projekts speichern, mit dem gemischten Spline als Lauf
# Die Zeile am Fuß der Spalte für eine Mischung, die Rückgängig aus dem Projekt nahm oder die sich nicht speichern ließ.
mixing-plan = Diese Mischung ist nicht im Projekt
# Für eine gespeicherte Mischung, der weniger als zwei Profile zum Mischen bleiben.
mixing-plan-kept = Lauf { $run } bleibt, wie er war: Eine Mischung braucht zwei Profile
# Die Mischung ist so im Projekt: die Zeile am Fuß der Spalte, nach einem Haken.
mixing-in-project = Im Projekt als Lauf { $run }, { $name }
mixing-show-in-project = Im Projekt zeigen
mixing-show-in-project-tip = Lauf { $run } in der Ansicht „Anpassung“ zeigen, seine Zeile im Laufprotokoll ausgewählt
mixing-why-no-project = Noch kein Projekt: zuerst die zu mischenden Profile öffnen (Strg+O)
# „Anpassung“ ist die Ansicht: Nur dort wird angepasst.
mixing-why-no-fits = Noch keine Anpassungen zum Mischen: zuerst die Profile in der Ansicht „Anpassung“ anpassen
mixing-why-fewer =
    Zwei oder mehr Profile mit einer Anpassung vom Grad { $degree } mit { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitten und { mixing-group-joined }
    } wählen: Die Mischung ist sofort im Projekt
mixing-why-failed = Diese Anpassungen lassen sich nicht mischen: { $error }
mixing-status-added = { $name } als Lauf { $run } zum Projekt hinzugefügt
# Eine Änderung einer gespeicherten Mischung, die sich nicht an Ort und Stelle aktualisieren lässt, ergab eine neue ($old: der Lauf, der bleibt; $error: warum).
mixing-status-added-instead = { $name } als Lauf { $run } zum Projekt hinzugefügt. Lauf { $old } bleibt, wie er war: { $error }.
mixing-being-fitted = { $name } wird gerade angepasst
mixing-status-failed = Die Mischung wurde nicht hinzugefügt: { $error }

## Der Name der Mischung, sein Feld in der Spalte und die Titelzeile des Blatts

mixing-label-name = Name
mixing-name-tip = Der Name der Mischung: aus den Namen ihrer Profile nach Gewicht gemischt, bis ein eigener eingegeben wird; ein geleertes Feld mischt ihn wieder
mixing-title-empty = Neue Mischung
# Woraus die Mischung besteht, der Tooltip des Titels: ihre Teile durch Kommas getrennt („NACA 2412 0,600, NACA 0012 0,400“).
mixing-composition-part = { $name } { $weight }
# Die Worte nach dem Titel.
mixing-title-count =
    { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profile
    }
# Dasselbe für eine Mischung im Projekt ($airfoils: mixing-title-count).
mixing-title-run = Lauf { $run }, { $airfoils }
# Dasselbe, wo die Mischung auf dem Blatt anders ist als ihr Lauf.
mixing-title-differs = Weicht von Lauf { $run } ab, { $airfoils }
# Der Tooltip des Plus in der Leiste der Liste, und warum es nicht verfügbar ist.
mixing-new-tip = Eine weitere Mischung beginnen: Diese bleibt in der Liste
mixing-new-why = Die Mischung auf dem Blatt ist schon eine neue: Profile hinzufügen
mixing-status-new = Neue Mischung
mixing-export-tip = Die Mischung exportieren
# Warum die Exporte warten: Die Mischung auf dem Blatt ist eine andere als ihr Lauf.
mixing-export-update = Zuerst „Mischung aktualisieren“: Die Exporte schreiben Lauf { $run }, wie das Projekt ihn enthält
# Die Linie einer Quelle im Profil, beim Überfahren ($fit: mixing-fit-item).
mixing-source-tip = { $name }: { $fit }

## Das Blatt, die Liste der Mischungen und das Diagramm (mix_sheet.rs, mix_list.rs)

mixing-airfoils = Profile
# Die Liste der Mischungen des Projekts.
mixing-mixes = Mischungen
mixing-mixes-count =
    { $count ->
        [one] { $count } Mischung
       *[other] { $count } Mischungen
    }
# Dasselbe mit Filtern: wie viele davon übrig bleiben.
mixing-mixes-count-shown =
    { $shown } von { $count ->
        [one] { $count } Mischung
       *[other] { $count } Mischungen
    }
# Der Tooltip der Anzahl, ein Satz (mit Filtern der zweite).
mixing-mixes-count-tip =
    { $count ->
        [one] { $count } Mischung
       *[other] { $count } Mischungen
    } im Projekt.
mixing-mixes-count-tip-shown =
    { $shown } von { $count ->
        [one] { $count } Mischung
       *[other] { $count } Mischungen
    } im Projekt { $shown ->
        [one] passt
       *[other] passen
    } zu den Filtern.
# In der Spalte „Nummer“: die Mischung auf dem Blatt, noch nicht im Projekt.
mixing-draft = Entwurf
# Die Tooltips des Papierkorbs in der Leiste der Liste: für eine gespeicherte Mischung, für mehrere, für den Entwurf, ohne Mischung im Projekt, ohne Auswahl.
mixing-delete-tip = Die ausgewählte Mischung aus dem Projekt löschen (Entf). Rückgängig (Strg+Z) holt sie zurück
mixing-delete-several-tip = Die ausgewählten Mischungen aus dem Projekt löschen (Entf). Rückgängig (Strg+Z) holt sie zurück
mixing-discard-tip = Diesen Entwurf verwerfen
mixing-delete-none = Keine Mischung zum Löschen
mixing-select-mixes-first = Zuerst Mischungen in der Liste auswählen
mixing-none-yet = Noch keine Mischungen im Projekt
mixing-copy-tip = Ausgewählte Mischungen mit Spaltenköpfen als tabulatorgetrennten Text kopieren (Strg+C)
mixing-status-copied =
    { $count ->
        [one] { $count } Mischung
       *[other] { $count } Mischungen
    } kopiert
# Der Filter der Liste wie der des Laufprotokolls (runlog-filter-hint, log-filter-field-tip) und seine Marken.
mixing-filter-hint = Mischungen filtern: Wörter oder ein Vergleich wie >12 (maximale Dicke in %)
# $number: eine Zahl mit dem Dezimalzeichen, das der Filter liest.
mixing-filter-tip =
    Mischungen über alle Spalten filtern, zusätzlich zu den aktiven Spaltenfiltern.
    Jedes Wort muss passen. Text passt auch auf Wortteile (etwa einen Teil des Namens eines gemischten Profils).
    Vergleiche filtern die maximale Dicke in % (>12, <={ $number }); =spitz findet nur Zellen mit genau diesem Inhalt.
    Eingabe übernimmt den Filter und kehrt zur Tabelle zurück (Strg+F oder / setzt den Fokus auf das Filterfeld).
mixing-invert-tip = Filter umkehren: die Mischungen anzeigen, auf die er nicht passt
mixing-token-not-tip = Zeigt die Mischungen, auf die die Filter nicht passen
mixing-token-comparison-tip = Ein Vergleich ohne Spalte prüft die maximale Dicke in %: zum Bearbeiten klicken
mixing-no-match = Keine Mischung passt zu diesen Filtern.
mixing-reset-columns-tip = Spalten auf ihre Standardreihenfolge zurücksetzen (Nummer, Mischung, Maximale Dicke, ...)
# Eine Zelle ohne Wert (ein Profil ohne Wölbung hat keine Wölbungsrücklage) und ihr Tooltip.
mixing-none = Entfällt
mixing-none-tip = Für diese Mischung gibt es keinen Wert
# Die zwei Ansichten der Liste: eine Zeile je Mischung, oder transponiert eine Spalte je Mischung.
mixing-view = Ansicht der Mischungen
mixing-view-tip = Zwischen Zeilen (R) und Spalten (P) wechseln
mixing-view-rows-tip = Tabelle mit einer Zeile je Mischung (R; mit P zur Spaltenansicht transponieren)
mixing-view-columns-tip = Transponierte Tabelle mit einer Spalte je Mischung (P; erneut P für die Zeilenansicht)
mixing-only-differences-tip = Zeilen ausblenden, die für alle angezeigten Mischungen gleich sind
mixing-no-differences = Diese Mischungen unterscheiden sich in den angezeigten Spalten nicht.
mixing-hide-table = Mischungen ausblenden (Strg+Umschalt+E)
# In Ansicht, anstelle des Eintrags für das Laufprotokoll.
mixing-menu-mixes = Mis&chungen
mixing-show-table = Mischungen einblenden (Strg+Umschalt+E)
# Die Köpfe der Tabelle.
mixing-head-mix = Mischung
mixing-head-number = Nummer
mixing-head-number-tip = Die Nummer, die die Mischung als Lauf im Projekt hat
mixing-head-thickness = Maximale Dicke
mixing-head-thickness-at = Dickenrücklage
mixing-head-camber = Maximale Wölbung
mixing-head-camber-at = Wölbungsrücklage
mixing-head-radius = Nasenradius
# Eine Nase ohne Radius, eine Ecke.
mixing-radius-sharp = spitz
# Wie viele der gemischten Profile nicht auf Einheitstiefe liegen und nicht ausgerichtet sind (die Zeile unter denen der Profile), der Knopf, der ein solches Profil markiert, was er bedeutet und was zu tun ist, beim Überfahren.
mixing-off-chord = { $count } nicht ausgerichtet
mixing-off-chord-row = { $name } ausrichten
mixing-off-chord-row-tip = Die Punkte verlaufen nicht von (0, 0) bis (1, 0), und das Profil ist nicht ausgerichtet. Die Mischung nimmt jedes Profil so, wie es liegt: hier wählen, woran dieses ausgerichtet wird.
mixing-off-chord-tip = Die Punkte dieser Profile verlaufen nicht von (0, 0) bis (1, 0), und sie sind nicht ausgerichtet. Die Mischung nimmt jedes Profil so, wie es liegt: zuerst die Profile mit diesem Zeichen ausrichten, mit dem Zeichen in ihrer Zeile.
mixing-add-airfoil = Profil hinzufügen
mixing-add-airfoil-tip = Ein Profil des Projekts zum Mischen wählen
mixing-equal = Gleiche Gewichte
mixing-equal-tip = Den nicht gesperrten Profilen gleiche Anteile dessen geben, was die gesperrten übrig lassen
mixing-equal-done = Die nicht gesperrten Gewichte sind bereits gleich
# Mit einem gemischten Profil und ohne eines.
mixing-needs-another = Eine Mischung braucht zwei Profile: ein weiteres hinzufügen
mixing-needs-two = Eine Mischung braucht zwei Profile
# Die Auswahl der Anpassung einer Zeile, für Bildschirmleser benannt, und ihre Einträge.
mixing-fit-name = Anpassung von { $name }
mixing-fit-tip = Die Anpassung dieses Profils, die gemischt wird: die neueste der Gruppe, sofern keine andere gewählt ist, eine abgebrochene nur, wenn alle abgebrochen sind
mixing-fit-item =
    Lauf { $run }, { $points } { $count ->
        [one] Kontrollpunkt
       *[other] Kontrollpunkte
    }
# Dasselbe, wo die Gruppe Anpassungen beliebiger Stetigkeit hat ($item: mixing-fit-item, $continuity: C3 und Ähnliches).
mixing-fit-item-joined = { $item }, { $continuity }
# Ein Eintrag einer abgebrochenen Anpassung und einer Anpassung einer
# abgebrochenen Suche ($item: mixing-fit-item).
mixing-fit-item-cancelled = { $item }, abgebrochen
mixing-fit-item-search-cancelled = { $item }, aus einer abgebrochenen Suche
# Das Gewichtsfeld einer Zeile, für Bildschirmleser benannt.
mixing-weight-name = Gewicht von { $name }
mixing-weight-tip = Sein Anteil an der Mischung, 0 bis 1: Die anderen nicht gesperrten Gewichte machen Platz
mixing-weight-locked = Gesperrt: das Gewicht entsperren, um es zu ändern
mixing-lock = Gewicht von { $name } sperren
mixing-lock-tip = Dieses Gewicht halten, während sich die anderen ändern
mixing-unlock-tip = Dieses Gewicht wieder ändern lassen
mixing-lock-refused = Zwei Gewichte bleiben entsperrt, damit sich die anderen bewegen können
mixing-remove = { $name } entfernen
mixing-remove-tip = Dieses Profil aus der Mischung nehmen
# Die Griffe des Diagramms: der einer Speiche, für Bildschirmleser benannt, und die Mitte.
mixing-handle = Gewicht von { $name } im Diagramm
mixing-handle-tip = Entlang der Speiche ziehen oder die Pfeiltasten verwenden
mixing-handle-locked-tip = Gesperrt: sein Gewicht entsperren, um es zu bewegen
mixing-centre = Mitte der Mischung
mixing-centre-tip = Ziehen, um alle nicht gesperrten Gewichte zugleich zu bewegen
# Der Hinweis auf gewählte Profile ohne Anpassung der Gruppe ($names: ihre Namen; $m: die aufgeführten Profile).
mixing-unfitted =
    { $n } von { $m } Profilen { $n ->
        [one] hat
       *[other] haben
    } keine Anpassung vom Grad { $degree } mit { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitten und { mixing-group-joined }
    }: { $names }
# Der Hinweis auf Quellen der bearbeiteten gespeicherten Mischung, deren Profil das Projekt nicht mehr enthält ($names: ihre Namen).
mixing-missing-notice =
    { $names } { $n ->
        [one] ist
       *[other] sind
    } nicht mehr im Projekt: nicht in der Mischung
# Beide Hinweise in einem ($unfitted: mixing-unfitted; $missing: mixing-missing-notice).
mixing-notice-both = { $unfitted }. { $missing }
# Die gemischten Anpassungen ohne C-Stetigkeit, die beim Mischen erhalten bleibt ($best: C3 oder die höchste, die der Grad zulässt).
mixing-rough =
    { $n ->
        [one] Eine Anpassung hat
       *[other] { $n } Anpassungen haben
    } an den Übergängen nicht { $best }, daher ist die Mischung dort weniger glatt. Mit Stetigkeit { $best } neu anpassen: C1 bis C3 bleiben beim Mischen erhalten, G1 bis G3 nicht. Nicht { $best }: { $names }
# Der Knopf darunter, wenn die Profile Anpassungen mit dieser Stetigkeit haben.
mixing-newer-fits = Deren glatte Anpassungen mischen
mixing-newer-fits-tip = Statt der jetzt gemischten die neuesten Anpassungen dieser Profile mischen, die beim Mischen glatt bleiben
mixing-remove-them = Diese entfernen
mixing-remove-them-tip = Die nicht gemischten Profile aus der Liste nehmen
mixing-unfitted-row =
    Keine Anpassung vom Grad { $degree } mit { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitten und { mixing-group-joined }
    }: nicht in der Mischung
mixing-invitation = Profile zum Mischen hinzufügen
mixing-invitation-text = Die Anpassungen von Profilen mit gleichem Grad und gleicher Anzahl Abschnitte mischen, mit Gewichten, die im Diagramm gesetzt werden. Die Mischung ist exakt, denn ihre Kontrollpunkte sind die gewichtete Summe derer der Anpassungen.
# Der Knopf darunter in einem Projekt mit gespeicherten Mischungen und ein Eintrag seiner Liste.
mixing-open-stored = Gespeicherte Mischung bearbeiten
mixing-open-stored-tip = Eine Mischung dieses Projekts mit ihren Profilen, Gewichten und Sperren wieder öffnen
mixing-stored-item = { $name }, Lauf { $run }

## Die Liste „Profil hinzufügen“

mixing-search = Profile suchen
mixing-popup-fits =
    { $count ->
        [0] keine Anpassung
        [one] { $count } Anpassung
       *[other] { $count } Anpassungen
    }
mixing-popup-no-fit =
    Keine Anpassung vom Grad { $degree } mit { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitten und { mixing-group-joined }
    }
mixing-popup-chosen = Bereits in der Mischung
mixing-popup-itself = Das ist die Mischung selbst
mixing-popup-made-of-it = Aus dieser Mischung gemischt
mixing-popup-none = Kein Profil passt

## Eine Mischung speichern, bearbeiten und löschen

# Ein Name, den ein anderes Profil des Projekts trägt, nummeriert.
mixing-name-numbered = { $name } ({ $count })
mixing-status-updated = Mischung { $run }, { $name }, aktualisiert
mixing-status-not-updated = Die Mischung wurde nicht aktualisiert: { $error }
mixing-update = Mischung aktualisieren
mixing-update-tip = Die Mischung über Lauf { $run } und sein Profil speichern, ihre Nummern bleiben
# Die Zeile am Fuß der Spalte, wenn die Mischung eine andere ist als ihr Lauf, was sich auch geändert hat (eine Anpassung, ein Gewicht, die betrachtete Gruppe): wofür „Mischung aktualisieren“ da ist.
mixing-plan-update = Diese Mischung weicht von Lauf { $run } ab, wie ihn das Projekt enthält
mixing-status-adjusting = Mischung { $run } in Bearbeitung, { $name }
mixing-status-deleted = Mischung { $run }, { $name }, gelöscht. Rückgängig (Strg+Z) holt sie zurück
mixing-status-deleted-several = { $count } Mischungen gelöscht. Rückgängig (Strg+Z) holt sie zurück
mixing-menu-delete = Mischung löschen
mixing-menu-delete-several = { $count } Mischungen löschen
# In Bearbeiten und Läufe, für die Liste der Mischungen.
mixing-menu-copy-selected = Ausgewählte Mischungen &kopieren
mixing-menu-delete-selected = Ausgewählte Mischungen &löschen
mixing-menu-filter = Mischungen &filtern
mixing-not-a-mix = Lauf { $run } ist keine Mischung
# Der Hinweis auf Anpassungen, die eine gespeicherte Mischung nannte und die fehlen ($names: ihre Profile).
mixing-gone =
    { $n ->
        [one] Die Anpassung von { $names }, die Lauf { $run } mischte, ist nicht mehr im Projekt: Stattdessen wird die neueste Anpassung des Profils in dieser Gruppe gemischt
       *[other] Die Anpassungen von { $names }, die Lauf { $run } mischte, sind nicht mehr im Projekt: Stattdessen werden die neuesten Anpassungen der Profile in dieser Gruppe gemischt
    }
# Eine Quelle der gespeicherten Mischung, deren Profil das Projekt nicht mehr enthält.
mixing-missing-row = Nicht mehr im Projekt: nicht in der Mischung

## Die Brücken aus der Anpassung: Läufe > Mischung bearbeiten und Ausgewählte Profile mischen, das Zeilenmenü der Liste

mixing-menu-adjust = Mischung &bearbeiten
mixing-menu-mix-selected = Ausgewählte Profile &mischen
mixing-adjust-why = Zuerst einen Mischungslauf anzeigen oder auswählen: „Mischung bearbeiten“ öffnet eine gespeicherte Mischung
mixing-adjust-why-open = Diese Mischung ist auf dem Blatt
# „Läufe“ in der Ansicht „Mischung“: eine weitere Mischung, und eine Kopie der in der Liste ausgewählten.
mixing-menu-new = Neue &Mischung
mixing-menu-duplicate-selected = Mischung dup&lizieren
mixing-duplicate-why = Zuerst eine Mischung in der Liste auswählen
mixing-select-first = Zuerst Profile oder Läufe im Laufprotokoll auswählen
mixing-selected-no-fits = Die ausgewählten Profile haben noch keine Anpassungen zum Mischen: zuerst anpassen
mixing-status-mixing =
    { $count ->
        [one] { $count } Profil wird gemischt
       *[other] { $count } Profile werden gemischt
    }
# Dasselbe, wenn $rest der gewählten Profile keine Anpassung der gemischten Gruppe haben: $count werden gemischt.
mixing-status-mixing-some = { mixing-status-mixing }; { $rest } { $rest ->
        [one] hat
       *[other] haben
    } keine Anpassung vom Grad { $degree } mit { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitten und { mixing-group-joined }
    }

## Die Schritte des Rückgängig-Verlaufs der Mischung, wie Bearbeiten > Rückgängig und Wiederholen sie nennen

mixing-step-add = { $name } hinzufügen
mixing-step-remove = { $name } entfernen
mixing-step-remove-several =
    { $count ->
        [one] { $count } Profil entfernen
       *[other] { $count } Profile entfernen
    }
mixing-step-adjust = Mischung { $run } bearbeiten
mixing-step-new = Neue Mischung
mixing-step-airfoils = Ausgewählte Profile mischen
mixing-step-duplicate = Mischung duplizieren
mixing-step-delete = { $name } löschen
mixing-step-delete-several = { $count } Mischungen löschen
mixing-step-name = Name
mixing-step-group = Splinegruppe
mixing-step-fit = Anpassung von { $name }
mixing-step-lock = { $name } sperren
mixing-step-unlock = { $name } entsperren
mixing-step-weights = Gewichte
# „Zum Projekt hinzufügen“ und „Mischung aktualisieren“.
mixing-step-store = { $name } zum Projekt hinzufügen
mixing-step-update = Mischung { $run } aktualisieren
# Was das Rückgängigmachen bewirkt hat, und warum es (oder das Wiederholen) nichts bewirkt hat ($error: ein Grund, der dem Doppelpunkt folgt).
mixing-status-add-undone = Lauf { $run }, { $name }, aus dem Projekt genommen
mixing-status-delete-undone = Mischung { $run }, { $name }, wiederhergestellt
mixing-status-delete-several-undone = { $count } Mischungen wiederhergestellt
mixing-status-not-undone = Nicht rückgängig gemacht: { $error }
mixing-status-not-redone = Nicht wiederholt: { $error }
mixing-step-deleted = Bearbeiten > Wiederherstellen kann noch Läufe von { $name } zurückholen
