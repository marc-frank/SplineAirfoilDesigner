# SplineAirfoilDesigner core: deutsche (de) Texte des Anwendungskerns
# (Fluent): Fehler, Dateifehler, Spalten des Laufprotokolls, Anzeigenamen,
# Meldungen der Suche und des Projekts. Jede Id beginnt mit "core-".
#
# Textregeln (Logbook): Satzanfang groß, ausgeschrieben, keine
# Doppelpunkte am Ende von Beschriftungen, keine Emoji, Aufzählungszeichen
# oder Mittelpunkte; unpersönliche Anrede.

## Hilfen (spline_airfoil_designer::i18n)

# Die letzten beiden Glieder einer Aufzählung („a, b und c“); $head hält
# die Glieder vor dem letzten, mit „, “ verbunden.
core-list-and = { $head } und { $last }
# Drei oder mehr aufeinanderfolgende Zahlen: „1 bis 3“.
core-list-range = { $first } bis { $last }

## Profil- und Spline-Dateien (io.rs)

# Ein Fehler in einer Profildatei; $count ist, wie oft der Punkt dasteht
# (2 oder mehr).
core-mistake-repeated = { $count ->
    [2] Steht zweimal hintereinander
   *[other] Steht { $count }-mal hintereinander
}
core-mistake-repeated-outline = { $points ->
    [one] Die ganze Kontur noch einmal, 1 weiterer Punkt
   *[other] Die ganze Kontur noch einmal, { $points } weitere Punkte
}
core-mistake-after-trailing-edge = Ein überzähliger Punkt nach der abschließenden Hinterkante
core-mistake-spike = Ragt aus der Kontur heraus: Tippfehler
core-mistake-far-off = Weit abseits der übrigen Kontur
core-export-no-coordinates = Keine Koordinaten zum Exportieren.
core-export-no-control-points = Keine Kontrollpunkte zum Exportieren.
core-export-no-degree = Der Spline hat keinen Grad.
core-export-knot-vectors = Je Abschnitt wird ein Knotenvektor benötigt.
core-export-knot-length = Die Länge des Knotenvektors muss Anzahl der Kontrollpunkte + Grad + 1 sein.
core-spline-file-count = { $path }: { $expected } Kontrollpunkte erwartet, { $found } gefunden.

## Konturen, Abschnitte und Schnitte (geometry.rs)

core-leading-edge-empty = In einer leeren Koordinatenliste lässt sich keine Vorderkante finden
core-sections-at-least-one = num_sections muss >= 1 sein, ist aber { $count }
core-sections-too-few-points = { $count ->
    [one] Für 1 Abschnitt werden mindestens { $least } Punkte benötigt, vorhanden sind { $points }
   *[other] Für { $count } Abschnitte werden mindestens { $least } Punkte benötigt, vorhanden sind { $points }
}
core-sections-too-few-side-points = { $count ->
    [one] Für 1 Abschnitt werden auf jeder Seite der Vorderkante mindestens { $least } Punkte benötigt, vorhanden sind { $upper } und { $lower }
   *[other] Für { $count } Abschnitte werden auf jeder Seite der Vorderkante mindestens { $least } Punkte benötigt, vorhanden sind { $upper } und { $lower }
}
# Der Name eines Profils, dem weder Datei noch erste Zeile einen geben.
core-airfoil-unnamed = Profil
# Die Fehler eines Schnitts (nach „...cut: “).
core-cut-seams = er hat { $junctions ->
    [one] 1 Übergang
   *[other] { $junctions } Übergänge
}, aber { $seams ->
    [one] 1 Nahtstelle
   *[other] { $seams } Nahtstellen
}
core-cut-junction-at-point = Übergang { $junction } liegt auf Punkt { $point }, nicht innerhalb einer Kontur aus { $points } Punkten
core-cut-junction-after-point = Übergang { $junction } ist nach Punkt { $after } eingefügt, nicht innerhalb einer Kontur aus { $points } Punkten
core-cut-junction-not-finite = Übergang { $junction } ist an einem Punkt eingefügt, der nicht endlich ist
core-cut-not-increasing = seine Übergänge sind nicht aufsteigend sortiert
core-cut-junction-between-one = Übergang { $junction } ist zwischen den Punkten { $after } und { $next } eingefügt, die zusammenfallen
core-cut-corner-not-looked-for = Übergang { $junction } ist eine Ecke, laut den Einstellungen wird aber nicht nach Ecken gesucht
core-cut-corner-inserted = Übergang { $junction } ist eine Ecke, ist aber zwischen Punkten eingefügt
core-cut-neither = Übergang { $junction } ist weder ein Übergang der Aufteilung noch eine Ecke
core-cut-beyond-layout = { $sections ->
    [one] Übergang { $junction } ist Übergang { $layout } einer Aufteilung in 1 Abschnitt
   *[other] Übergang { $junction } ist Übergang { $layout } einer Aufteilung in { $sections } Abschnitte
}
core-cut-layout-order = die Übergänge seiner Aufteilung sind nicht in der richtigen Reihenfolge

## Anpassungseinstellungen und Ergebnisse (models.rs)

core-optimizer-varpro-tip =
    Levenberg-Marquardt Variable Projection (bspline-varpro).
    Toleranzmodus: möglichst wenige Kontrollpunkte innerhalb einer Toleranz, mit den eingestellten Knoten.
    Geometrische (G) oder parametrische (C) Stetigkeit je Übergang.
    Empfohlen für Ergebnisse in CAD-Qualität.
core-optimizer-direct-lsq-tip =
    Direct LSQ: ein einziger Lösungsschritt, keine Iteration.
    Eine Ausgleichsrechnung nach kleinsten Quadraten mit Nebenbedingungen auf gleichmäßigen Knoten;
    die Datenparameter ergeben sich aus dem Punktabstand („Parametrisierung“).
    Parametrische Stetigkeit; Übergänge fest oder frei („Übergänge“).
    Am schnellsten, aber ungenauer als VarPro LM.
# Was eine Toleranz begrenzt, wie das Fenster es anzeigt.
core-metric-max-deviation = Maximale Abweichung
core-metric-rms-deviation = RMS-Abweichung
core-settings-bezier-count = Eine Bézier-Kurve vom Grad { $degree } hat { $count } Kontrollpunkte, nicht { $got }
core-settings-continuity-degree = { $continuity }-Stetigkeit erfordert Grad >= { $minimum }, eingestellt ist { $degree }
core-settings-continuity-entries = { $sections ->
    [one] 1 Abschnitt hat
   *[other] { $sections } Abschnitte haben
} { $junctions ->
    [one] 1 Übergang
   *[other] { $junctions } Übergänge
}, aber es { $entries ->
    [one] wurde 1 Stetigkeitsangabe
   *[other] wurden { $entries } Stetigkeitsangaben
} gemacht
core-settings-invalid-continuity = Ungültige Stetigkeit { $spec } an einem Übergang; zum Beispiel G2 oder C1 verwenden
core-settings-spec-degree = { $spec }-Stetigkeit erfordert Grad >= { $minimum }
core-settings-parameterization = parameterization muss „centripetal“ oder „arc_length“ sein, nicht { $value }
core-settings-knot-placement = knot_placement muss „uniform“ oder „free“ sein, nicht { $value }
core-settings-tolerance-metric = tolerance_metric muss „max_deviation“ oder „rms_deviation“ sein, nicht { $value }
core-settings-tolerance-positive = tolerance muss positiv sein, nicht { $value }
core-settings-knot-gap = min_knot_gap muss zwischen 0 und 0,5 liegen, nicht { $value }
# Die Fehler einer angepassten Kurve (nach „...curve: “).
core-curve-no-control-points = sie hat keine Kontrollpunkte
core-curve-knot-vectors = sie hat { $sections } Abschnitte aus Kontrollpunkten, aber nicht ebenso viele Knotenvektoren
core-curve-section-degree = Abschnitt { $section } ist keine Kurve vom Grad { $degree } ({ $reason })

## Profile mischen (mixing.rs)

# Wie ein Lauf entstand, der eine Mischung ist, wo der einer Anpassung
# seinen Optimierer nennt.
core-method-mix = Mischung
# Die Meldung, die die Kurve einer Mischung behält (gespeichert wird die
# englische): $count Anpassungen wurden gemischt.
core-mix-message = { $count ->
    [one] Aus 1 Anpassung nach Gewicht gemischt.
   *[other] Aus { $count } Anpassungen nach Gewicht gemischt.
}
# Warum eine gespeicherte Mischung nicht an ihrer Stelle aktualisiert
# werden kann (Mischung aktualisieren), ein Grund, der einem Doppelpunkt
# folgt, wie die zum Rückgängigmachen unten; $run ist die Nummer des
# Mischungslaufs, $airfoil der Name des Mischungsprofils.
core-mix-update-gone = Lauf { $run } ist nicht mehr im Projekt
core-mix-update-not-mix = Lauf { $run } ist keine Mischung
core-mix-update-other-runs = { $airfoil } hat neben seiner Mischung weitere Läufe, angepasst an die Kontur, die das Aktualisieren der Mischung ersetzen würde
core-mix-update-own-source = Eine Mischung kann nicht eine ihrer eigenen Quellen sein
# Warum sich das Speichern einer Mischung nicht rückgängig machen oder
# wiederholen lässt (Rückgängig im Mischen); $run ist die Nummer des
# Mischungslaufs, $airfoil der Name eines Profils.
core-mix-step-there = Lauf { $run } ist bereits im Projekt
core-mix-step-changed = Lauf { $run } wurde seitdem geändert
core-mix-step-airfoil-there = { $airfoil } ist bereits im Projekt
core-mix-step-airfoil-gone = { $airfoil } ist nicht mehr im Projekt
core-mix-step-airfoil-changed = { $airfoil } wurde seitdem geändert
core-mix-step-other-runs = { $airfoil } hat jetzt weitere Läufe
core-mix-step-name = Ein anderes Profil heißt jetzt { $airfoil }
# $airfoil ist der Name der anderen Mischung.
core-mix-step-source = Lauf { $run } ist eine Quelle der Mischung { $airfoil }

## Der Anpassungsbericht (analysis.rs)

# Eine Zeile für die Statuszeile, nach dem Namen des Profils.
core-summary = maximale Abweichung { $max }, RMS { $rms }, { $count } Kontrollpunkte
core-summary-tolerance = maximale Abweichung { $max }, RMS { $rms }, { $count } Kontrollpunkte (Toleranz { $tolerance })
core-summary-rms-tolerance = maximale Abweichung { $max }, RMS { $rms }, { $count } Kontrollpunkte (RMS-Toleranz { $tolerance })

## Spalten des Laufprotokolls (runs_table.rs): Namen und Tooltips, wie das Fenster sie zeigt

core-column-run = Lauf
core-column-run-tip = Reihenfolge, in der die Läufe gerechnet wurden; die Nummer bleibt erhalten, wenn andere Läufe gelöscht werden
core-column-airfoil = Profil
core-column-airfoil-tip = Das Profil des Laufs
core-column-optimizer = Optimierer
core-column-goal = Ziel
core-column-tolerance = Toleranz
core-column-tolerance-tip = Die Toleranz, die die Suche für ihr Kriterium einhalten musste
core-column-target = Kriterium
core-column-target-tip = Was die Toleranz begrenzt: der größte Abstand eines Punkts zur Kurve oder der RMS-Wert aller Abstände (quadratischer Mittelwert)
core-column-knots = Knoten
core-column-knot-spacing = Knotenabstand
core-column-knot-spacing-tip = Kleinster Abstand der freien Knoten, als Anteil eines Abschnitts
core-column-parameterization = Parametrisierung
core-column-degree = Grad
core-column-control-points = Kontrollpunkte
core-column-control-points-tip =
    Kontrollpunkte je Abschnitt der Kurve (bei einer Toleranzsuche: der Anpassung, mit der sie endete).
    Unterscheiden sich die Abschnitte, wird jeder einzeln angegeben, vom Anfang der Kontur an, etwa 13, 12:
    Ein Abschnitt an einer Ecke der Daten erhält den Anteil an der Anzahl, den seine Punkte bestimmen.
    Sortiert wird nach der Summe aller Abschnitte; Bedingungen und das Diagramm der Läufe verwenden den größten Wert aller Abschnitte.
core-column-sections = Abschnitte
core-column-continuity = Stetigkeit
core-column-type = Art
core-column-per-junction = Je Übergang
core-column-per-junction-tip =
    Die Stetigkeit der Kurve an jedem Übergang, vom Anfang der Kontur an:
    G0 (C0), wo ein Übergang auf einer Ecke der Daten liegt; Direct LSQ verbindet mit C-Stetigkeit
core-column-g0-at-corners = G0 an Ecken
core-column-g0-at-corners-tip =
    Ein Übergang, der auf einer Ecke der Daten liegt, wird mit G0 (C0) verbunden:
    Bei einem Lauf mit einem solchen Übergang zeigt „Je Übergang“ das an
core-column-smoothing = Glättung
core-column-optimize-junctions = Übergänge optimieren
core-column-max-deviation = Maximale Abweichung
core-column-rms-deviation = RMS-Abweichung
core-column-iterations = Iterationen
core-column-evaluations = Auswertungen
core-column-time = Zeit
core-column-converged = Konvergiert
core-column-date = Datum
core-column-worst-point = Ungünstigster Punkt
core-column-worst-point-tip = Wo die maximale Abweichung liegt: x/c entlang der Sehne und Seite des Punkts, der am weitesten von der Kurve entfernt ist
core-column-runs-back = Läuft zurück
core-column-runs-back-tip = Wie weit die Kurve zwischen zwei benachbarten Punkten höchstens auf sich selbst zurückläuft, in Profiltiefen (0: Sie läuft vorwärts), was die Abweichungen an den Punkten nicht zeigen
core-column-curvature-extrema = Krümmungsextrema
core-column-curvature-extrema-tip = Die Maxima und Minima der Krümmung entlang der Kurve (Welligkeit)
core-column-inflections = Wendepunkte
core-column-inflections-tip = Wo die Krümmung entlang der Kurve das Vorzeichen wechselt
core-column-max-curvature = Maximale Krümmung
core-column-max-curvature-tip = Die größte Krümmung der Kurve, gemessen am Profil mit Profiltiefe 1
core-column-roughness = Rauheit
core-column-roughness-tip = Das Integral des Quadrats der Krümmungsänderung entlang der Kurve, ∫(dκ/ds)² ds
core-column-junction-gap = Spalt am Übergang
core-column-junction-gap-tip = Der größte Spalt zwischen den Enden zweier Abschnitte an einem Übergang
core-column-junction-angle = Winkel am Übergang
core-column-junction-angle-tip = Der größte Winkel zwischen den Tangenten zweier Abschnitte an einem Übergang, in Grad
core-column-junction-curvature-jump = Δκ am Übergang
core-column-junction-curvature-jump-tip = Der größte Sprung der Krümmung an einem Übergang
core-column-junction-slope-jump = Δ dκ/ds am Übergang
core-column-junction-slope-jump-tip = Der größte Sprung der Krümmungsänderung an einem Übergang
core-column-alignment = Ausrichtung
core-column-alignment-tip =
    Woran der Lauf ausgerichtet ist: wie eingelesen (Original) oder Vorderkante auf (0, 0) und Hinterkante auf (1, 0) nach der Sehne der Profilpunkte (Daten) oder seiner eigenen Kurve (Kurve)
core-column-junction-caution = Warnung am Übergang
core-column-junction-caution-tip =
    Ob die Krümmung oder die Krümmungsänderung an einem Übergang springt, obwohl die Stetigkeit des Übergangs das ausschließt:
    die Warnung des Berichts zu diesem Übergang
# Die Texte der Zellen des Laufprotokolls.
core-cell-goal-tolerance = Toleranz
core-cell-goal-fixed = Feste Anzahl
core-cell-knots-uniform = Gleichmäßig
core-cell-knots-free = Frei
core-cell-centripetal = Zentripetal
core-cell-arc-length = Bogenlänge
core-cell-geometric = Geometrisch
core-cell-parametric = Parametrisch
# Wo der ungünstigste Punkt liegt: sein x/c entlang der Sehne und seine Seite.
core-cell-worst-upper = { $x }, Oberseite
core-cell-worst-lower = { $x }, Unterseite
core-cell-worst-nose = Nase
core-cell-align-original = Original
core-cell-align-data = Daten
core-cell-align-curve = Kurve
core-cell-yes = ja
core-cell-no = nein

## Die Tabelle der Läufe als Parquet-Datei (runs_parquet.rs)

core-parquet-columns-once = Nicht jede Spalte der Lauftabelle ist genau einmal genannt.
core-parquet-no-number = Ein Lauf hat keine Nummer.
core-parquet-fewer-columns = Die Lauftabelle hat weniger Spalten als ihr Schema.

## Anpassungen und Toleranzsuchen (optimize)

core-chain-continuity-entries = { $expected ->
    [one] 1 Stetigkeitsangabe
   *[other] { $expected } Stetigkeitsangaben
} erwartet, { $got } erhalten.
core-search-tolerance-positive = Die Toleranz muss positiv sein.
core-search-section-too-short = Abschnitt { $section } hat { $points } Punkte, zu wenige für seine Endbedingungen: Diese benötigen { $count } Kontrollpunkte und damit mindestens { $least } Punkte.
core-search-bezier-too-few = Die Abschnitte haben zu wenige Punkte für Bézier-Kurven, die ihre Endbedingungen erfüllen.
# Wie eine Toleranzsuche endete. In Projektdateien englisch gespeichert;
# das Fenster zeigt sie in seiner Sprache. $counts sind die Kontrollpunkte
# je Abschnitt („13, 12“), $x das x/c, wo die genaueste Anpassung am
# weitesten abweicht, oder, in den -back-Meldungen, wo sie um $back der
# Profiltiefe auf sich selbst zurückläuft, mehr als die Toleranz und ihre
# Abweichung.
core-search-stopped = Abgebrochen.
core-search-within = Innerhalb der Toleranz { $tolerance }.
core-search-not-reached-fits =
    { $fits ->
        [one] Toleranz nach { $fits } Anpassung nicht erreicht; die genaueste Anpassung mit { $counts } Kontrollpunkten weicht nahe x { $x } am stärksten ab.
       *[other] Toleranz nach { $fits } Anpassungen nicht erreicht; die genaueste Anpassung mit { $counts } Kontrollpunkten weicht nahe x { $x } am stärksten ab.
    }
core-search-not-reached-limit =
    { $limit ->
        [one] Toleranz nicht erreicht: Mehr als { $limit } Kontrollpunkt lassen die Punkte eines Abschnitts nicht zu; die genaueste Anpassung mit { $counts } Kontrollpunkten weicht nahe x { $x } am stärksten ab.
       *[other] Toleranz nicht erreicht: Mehr als { $limit } Kontrollpunkte lassen die Punkte eines Abschnitts nicht zu; die genaueste Anpassung mit { $counts } Kontrollpunkten weicht nahe x { $x } am stärksten ab.
    }
core-search-not-reached-fits-back =
    { $fits ->
        [one] Toleranz nach { $fits } Anpassung nicht erreicht; die genaueste Anpassung mit { $counts } Kontrollpunkten läuft nahe x { $x } um { $back } auf sich selbst zurück.
       *[other] Toleranz nach { $fits } Anpassungen nicht erreicht; die genaueste Anpassung mit { $counts } Kontrollpunkten läuft nahe x { $x } um { $back } auf sich selbst zurück.
    }
core-search-not-reached-limit-back =
    { $limit ->
        [one] Toleranz nicht erreicht: Mehr als { $limit } Kontrollpunkt lassen die Punkte eines Abschnitts nicht zu; die genaueste Anpassung mit { $counts } Kontrollpunkten läuft nahe x { $x } um { $back } auf sich selbst zurück.
       *[other] Toleranz nicht erreicht: Mehr als { $limit } Kontrollpunkte lassen die Punkte eines Abschnitts nicht zu; die genaueste Anpassung mit { $counts } Kontrollpunkten läuft nahe x { $x } um { $back } auf sich selbst zurück.
    }
# Was eine Suche beendete, die ihre Toleranz nicht erreichte, als Satz.
core-search-reason-fits =
    { $fits ->
        [one] Die Suche endete nach { $fits } Anpassung.
       *[other] Die Suche endete nach { $fits } Anpassungen.
    }
core-search-reason-limit =
    { $limit ->
        [one] Mehr als { $limit } Kontrollpunkt lassen die Punkte eines Abschnitts nicht zu.
       *[other] Mehr als { $limit } Kontrollpunkte lassen die Punkte eines Abschnitts nicht zu.
    }
# Wie die eigene Toleranzsuche der Anpassungsbibliothek endete (Projekte der
# Python-Anwendung enthalten sie), gespeichert und zurückgelesen wie oben.
# $sections nennt jeden zurückgehaltenen Abschnitt, wie
# core-search-section-held ihn nennt, durch „; “ getrennt.
core-search-not-reached-refinement = Toleranz nicht erreicht: Die nächste Verfeinerung erfordert mehr Kontrollpunkte, als die Obergrenze zulässt ({ $sections }).
core-search-section-held = Abschnitt { $section }: { $count } von höchstens { $limit }
core-search-not-reached-knot-spacing = Toleranz nicht erreicht: Die ungünstigsten Segmente sind bereits so schmal, wie es der Knotenabstand { $spacing } zulässt.
core-search-not-reached-no-refinement = Toleranz nicht erreicht: Kein Segment lässt sich weiter verfeinern.
core-search-not-reached-rounds = Toleranz innerhalb von max_iterations nicht erreicht.
core-search-reason-refinement = Die nächste Verfeinerung erfordert mehr Kontrollpunkte, als die Obergrenze zulässt ({ $sections }).
core-search-reason-knot-spacing = Die ungünstigsten Segmente sind bereits so schmal, wie es der Knotenabstand { $spacing } zulässt.
core-search-reason-no-refinement = Kein Segment lässt sich weiter verfeinern.
core-search-reason-rounds = Die Suche endete an ihrer Obergrenze für Iterationen.

## Projektdateien: Stellen, Fehler und Warnungen (project)

# Warum das System eine Datei nicht lesen oder schreiben ließ: ein Grund,
# der einem Doppelpunkt folgt, daher ohne Punkt.
core-io-not-found = Die Datei oder der Ordner wurde nicht gefunden
core-io-denied = Der Zugriff ist verweigert, weil die Berechtigung fehlt oder ein anderes Programm darauf zugreift
core-io-in-use = Ein anderes Programm verwendet die Datei
core-io-disk-full = Der Datenträger ist voll
core-io-write-protected = Der Datenträger ist schreibgeschützt
core-io-network = Der Netzwerkpfad ist nicht erreichbar
# Jeder andere Grund; $text ist der Text des Systems in dessen Sprache.
core-io-other = Das System meldet: { $text }
# Eine Datei, die nicht ersetzt werden kann.
core-file-read-only = { $path } ist schreibgeschützt.
core-project-no-run-number = Das Projekt hat keine Nummer mehr für einen neuen Lauf.
core-project-no-search-number = Das Projekt hat keine Nummer mehr für eine neue Suche.
core-project-run-airfoil-missing = Das Profil von Lauf { $run } ist nicht im Projekt.
# Stellen einer Projektdatei, die Fehler nennen: „Profil 2 (e387), Lauf 5“.
core-place-airfoil = Profil { $index }
core-place-airfoil-named = Profil { $index } ({ $name })
core-place-airfoil-unknown = Profil
core-place-in = { $within }, { $item }
core-item-run = Lauf { $number }
core-item-search = Suche { $number }
core-item-fit = Anpassung { $number }
core-item-search-fit = Suche { $search }, Anpassung { $number }
# Ein Lauf, eine Suche oder eine Anpassung nach der Stelle in ihrer Liste:
# „2. Lauf“.
core-ordinal = { $n }.
core-item-nth-run = { $nth } Lauf
core-item-nth-search = { $nth } Suche
core-item-nth-fit = { $nth } Anpassung
# Ein Lauf oder eine Suche einer Liste der älteren Formate.
core-place-run = Lauf { $number }
core-place-search = Suche { $number }
# Ein Fehler an einer Stelle der Datei; $part ist ein Schlüssel der Datei
# (settings, cut, curve...), wie die Datei ihn schreibt.
core-error-at = { $place }: { $problem }.
core-error-at-part = { $place } { $part }: { $problem }.
# Warnungen beim Öffnen eines Projekts eines älteren Formats.
core-import-run-no-number = Lauf { $number }: Das Projekt hat keine Nummer mehr für ihn.
core-import-search-no-number = Suche { $number }: Das Projekt hat keine Nummer mehr für sie.
core-import-run-too-large = Lauf { $number } hat eine für ein Projekt zu große Nummer; er ist jetzt Lauf { $given }.
core-import-search-too-large = Suche { $number } hat eine für ein Projekt zu große Nummer; sie ist jetzt Suche { $given }.
core-import-run-twice = Lauf { $number } kam zweimal vor; der spätere ist jetzt Lauf { $given }.
core-import-search-twice = Suche { $number } kam zweimal vor; die spätere ist jetzt Suche { $given }.
core-import-search-missing = Lauf { $run } verweist auf eine Suche, die die Datei nicht enthält; er ist jetzt ein eigenständiger Lauf.
core-import-search-no-fits = Suche { $search } hat keine Anpassungen; sie wird ausgelassen.
core-import-fit-other-airfoil = Lauf { $run } war eine Anpassung der Suche { $search } an einem anderen Profil; er ist jetzt ein eigenständiger Lauf, ohne die Toleranz seiner Suche.
core-import-search-end-missing = Suche { $search } endete mit einer Anpassung, die sie nicht enthält; angezeigt wird ihre letzte Anpassung.
core-import-fit-other-cut = Lauf { $run } war eine Anpassung der Suche { $search } auf einem anderen Schnitt; er ist jetzt ein eigenständiger Lauf, ohne die Toleranz seiner Suche.
core-import-degree = Lauf { $run }: Seine Kurve ist vom Grad { $degree } mit { $count } Kontrollpunkten je Abschnitt, seine Einstellungen nannten Grad { $given } und { $asked }; sie sind jetzt die der Kurve.
core-import-report = Lauf { $run }: Sein Bericht passt nicht zu seiner Kurve; er wird ausgelassen.
core-import-cut-unknown = Lauf { $run }: Die Datei gibt nicht an, wie sein Profil für ihn geschnitten wurde; er wird mit dem Schnitt aus seinen Einstellungen dargestellt.
# Was der JSON-Leser zu einer Projektdatei sagt. Namen und Werte ($name,
# $value, $a, $b, $token) kommen mit ihren Anführungszeichen.
core-serde-at-line = { $problem } in Zeile { $line }, Spalte { $column }
core-serde-invalid-type = ungültiger Typ: { $unexpected }, erwartet: { $expected }
core-serde-invalid-value = ungültiger Wert: { $unexpected }, erwartet: { $expected }
core-serde-invalid-length = ungültige Länge { $length }, erwartet: { $expected }
core-serde-unknown-variant = unbekannte Variante { $name }, erwartet: { $expected }
core-serde-unknown-field = unbekanntes Feld { $name }, erwartet: { $expected }
core-serde-missing-field = Feld { $name } fehlt
core-serde-duplicate-field = Feld { $name } kommt doppelt vor
core-serde-eof-list = Dateiende beim Lesen einer Liste
core-serde-eof-object = Dateiende beim Lesen eines Objekts
core-serde-eof-string = Dateiende beim Lesen eines Texts
core-serde-eof-value = Dateiende beim Lesen eines Werts
core-serde-expected-ident = Bezeichner erwartet
core-serde-expected-value = Wert erwartet
core-serde-expected-token = { $token } erwartet
core-serde-expected-either = { $a } oder { $b } erwartet
core-serde-invalid-escape = ungültige Escape-Sequenz
core-serde-invalid-number = ungültige Zahl
core-serde-number-out-of-range = Zahl außerhalb des Wertebereichs
core-serde-invalid-code-point = ungültiger Unicode-Codepunkt
core-serde-control-character = Steuerzeichen (\u0000-\u001F) beim Lesen eines Texts gefunden
core-serde-key-string = Schlüssel muss ein Text sein
core-serde-lone-surrogate = einzelnes führendes Surrogat in Hex-Escape-Sequenz
core-serde-trailing-comma = überzähliges Komma am Ende
core-serde-trailing-characters = überzählige Zeichen am Ende
core-serde-hex-escape-end = unerwartetes Ende einer Hex-Escape-Sequenz
core-serde-recursion = Verschachtelungsgrenze überschritten
core-serde-found-boolean = Wahrheitswert { $value }
core-serde-found-integer = ganze Zahl { $value }
core-serde-found-float = Gleitkommazahl { $value }
core-serde-found-character = Zeichen { $value }
core-serde-found-string = Text { $value }
core-serde-found-null = null
core-serde-found-bytes = Bytefolge
core-serde-found-unit = leerer Wert
core-serde-found-sequence = Liste
core-serde-found-map = Objekt
core-serde-expected-float = eine Zahl oder „NaN“, „Infinity“ oder „-Infinity“
core-serde-expected-version = die ganze Zahl 3 oder 4 oder ein Versionstext
core-serde-expected-whole = eine ganze Zahl
core-serde-expected-unsigned = eine ganze Zahl von 0 bis 4294967295
core-serde-expected-signed = eine ganze Zahl von -2147483648 bis 2147483647
core-serde-expected-list = eine Liste
core-serde-expected-even = eine gerade Anzahl von Koordinaten
core-serde-expected-continuity = eine Stetigkeit wie G2 oder C1
core-serde-expected-key = ein Schlüssel
core-serde-expected-object = ein Objekt
core-serde-expected-two = zwei Koordinaten
core-serde-expected-junction = ein Punktindex oder ein eingefügter Übergang
core-serde-expected-any = ein Wert
core-serde-expected-boolean = ein Wahrheitswert
core-serde-expected-string = ein Text
core-serde-one-of = eines von { $names }
core-serde-either = { $a } oder { $b }
# Teile eines Laufs der älteren Formate: „Lauf 3, Anpassungseinstellungen“.
core-place-control-points = { $place }, Kontrollpunkte
core-place-spline-settings = { $place }, Spline-Einstellungen
core-place-fit-settings = { $place }, Anpassungseinstellungen
core-place-result = { $place }, Ergebnis
core-place-loss-history = { $place }, Werte der Zielfunktion
core-place-run-list = Liste der Läufe
core-place-metadata = Metadaten
core-place-airfoil-list = Liste der Profile
core-place-head = Dateikopf
# Was mit einem Wert einer Projektdatei nicht stimmt; $key ist sein Schlüssel.
core-json-missing = das Feld „{ $key }“ fehlt
core-json-not-object = es ist kein Objekt
core-json-not-number = „{ $key }“ ist keine Zahl
core-json-not-count = „{ $key }“ ist keine Anzahl
core-json-not-bool = „{ $key }“ ist weder true noch false
core-json-not-text = „{ $key }“ ist kein Text
core-json-not-list = „{ $key }“ ist keine Liste
core-json-point-short = ein Punkt von „{ $key }“ hat weniger als zwei Koordinaten
core-json-few-points = „{ $key }“ enthält weniger als zwei Punkte
core-json-junctions-split = die Indizes der Übergänge teilen die Koordinaten nicht auf
core-json-corner-junctions = „corner_junctions“ enthält etwas anderes als true oder false
core-json-corners-layout = die Übergänge an Ecken und aus der Aufteilung ergeben nicht die Indizes der Übergänge
core-json-lists-differ = seine Listen sind unterschiedlich lang
core-json-search-tolerance = die Suche hat keine Toleranz
# Läufe oder Suchen eines Optimierers, den es heute nicht gibt ($known:
# retired, früher vorhanden, oder unknown): $stored ist sein Name in der
# Datei, $shown der, als den sie angezeigt werden, $numbers ihre Nummern
# („1 bis 3 und 11“).
core-import-run-optimizer = { $count ->
    [one] Lauf { $numbers } entstand mit dem { $known ->
        [retired] nicht mehr vorhandenen
       *[unknown] unbekannten
    } Optimierer „{ $stored }“ und wird als { $shown } angezeigt.
   *[other] { $count } Läufe entstanden mit dem { $known ->
        [retired] nicht mehr vorhandenen
       *[unknown] unbekannten
    } Optimierer „{ $stored }“ und werden als { $shown } angezeigt: Läufe { $numbers }.
}
core-import-search-optimizer = { $count ->
    [one] Suche { $numbers } entstand mit dem { $known ->
        [retired] nicht mehr vorhandenen
       *[unknown] unbekannten
    } Optimierer „{ $stored }“ und wird als { $shown } angezeigt.
   *[other] { $count } Suchen entstanden mit dem { $known ->
        [retired] nicht mehr vorhandenen
       *[unknown] unbekannten
    } Optimierer „{ $stored }“ und werden als { $shown } angezeigt: Suchen { $numbers }.
}
core-import-run-continuity = Lauf { $run }: Die Stetigkeit „{ $named }“ ist unbekannt; sie ist jetzt G1.
core-import-search-continuity = Suche { $search }: Die Stetigkeit „{ $named }“ ist unbekannt; sie ist jetzt G1.
core-project-not-project = Die Datei ist keine Projektdatei: { $reason }.
core-project-holds-none = Die Datei ist keine Projektdatei, denn sie enthält kein Projekt.
core-project-version-invalid = Die Projektdateiversion { $version } ist ungültig.
core-project-format-begin = Ein Projekt des Formats { $format } muss mit seiner format_version beginnen.
core-project-version-unsupported = Die Projektdateiversion { $version } wird nicht unterstützt. Dafür wird eine neuere Version der Anwendung benötigt.
core-project-airfoil-id-twice = Profil { $airfoil }: Ein anderes Profil hat dieselbe Id.
# Was std zu einer Datei sagt, die nicht UTF-8 ist.
core-utf8-invalid = ungültige UTF-8-Folge aus { $length } Bytes ab Index { $index }
core-utf8-incomplete = unvollständige UTF-8-Bytefolge ab Index { $index }
# Was mit einer Einheit einer Projektdatei des Formats 3 nicht stimmt (nach
# ihrer Stelle). $key ist ein Schlüssel der Datei.
core-check-at-least-one = „{ $key }“ muss mindestens 1 sein, ist aber { $value }
core-check-too-large = „{ $key }“ ist { $value }, mehr als eine Datei aufnehmen kann
core-check-comes-before = „{ $missing }“ muss vor „{ $key }“ stehen
core-check-no-tolerance = sie hat keine Toleranz
core-check-not-of-layout = er hat { $junctions ->
    [one] 1 Übergang
   *[other] { $junctions } Übergänge
} und keine Aufteilung, aber { $sections ->
    [one] 1 Abschnitt hat
   *[other] { $sections } Abschnitte haben
} { $layout }
core-check-curve-degree = sie hat den Grad { $degree }, ihre Einstellungen aber den Grad { $settings }
core-check-curve-sections = { $has ->
    [one] sie hat 1 Abschnitt, ihr Schnitt ergibt aber { $sections }
   *[other] sie hat { $has } Abschnitte, ihr Schnitt ergibt aber { $sections }
}
core-check-values-sections = „{ $key }“ hat { $has ->
    [one] 1 Wert
   *[other] { $has } Werte
}, die Kurve aber { $sections ->
    [one] 1 Abschnitt
   *[other] { $sections } Abschnitte
}
core-check-values-junctions = „{ $key }“ hat { $has ->
    [one] 1 Wert
   *[other] { $has } Werte
}, die Kurve aber { $junctions ->
    [one] 1 Übergang
   *[other] { $junctions } Übergänge
}
core-check-report-point = „{ $key }“ ist Punkt { $point }, aber die Kontur hat nur { $points } Punkte
core-check-number-below = Nummer { $number } ist nicht kleiner als { $key }
core-check-run-number-taken = ein anderer Lauf hat die Nummer { $number }
core-check-search-number-taken = eine andere Suche hat die Nummer { $number }
core-check-layout-entries = er hat { $junctions ->
    [one] 1 Übergang
   *[other] { $junctions } Übergänge
}, aber { $entries ->
    [one] 1 Angabe
   *[other] { $entries } Angaben
} zur Aufteilung
core-check-corners-increasing = seine Ecken sind nicht aufsteigend sortiert
core-check-corner-junction = Ecke { $corner } ist keiner seiner Übergänge
core-check-history-lengths = „{ $key }“ hat { $has ->
    [one] 1 Wert
   *[other] { $has } Werte
}, „error“ aber { $errors }
core-check-comes-without = „{ $key }“ ist ohne „{ $other }“ angegeben
core-check-transform-finite = seine Nase und Hinterkante müssen endliche Punkte sein
core-check-transform-one-point = seine Nase und Hinterkante fallen zusammen
# Die Fehler dessen, woraus ein Mischungslauf gemacht ist (nach „...mix: “).
core-check-mix-empty = sie nennt keine Profile
core-check-mix-weights = ihre Gewichte müssen endlich und mindestens 0 sein und sich zu 1 addieren
core-check-mix-of-fit = eine Anpassung einer Suche kann keine Mischung sein
core-check-mix-of-itself = sie nennt ihren eigenen Lauf als Quelle
core-check-no-fits = sie hat keine Anpassungen
core-check-ended-on = sie endete nicht mit einer ihrer Anpassungen
core-check-fit-airfoil = ihr Profil ist nicht das ihrer Suche
core-check-fit-date = ihr Datum ist nicht das ihrer Suche
core-check-fit-cut = ihr Schnitt ist nicht der ihrer Suche
# Ein Speichern, das fehlschlug, und warum.
core-save-search-airfoil-missing = Das Profil von Suche { $search } ist nicht im Projekt.
core-save-run-search-missing = Die Suche { $search } von Lauf { $run } ist nicht im Projekt.

## Nachrichten zwischen dem Fenster der Browserversion und seinem Hintergrundprozess (wire.rs)

core-place-fit-request = Anpassungsauftrag
core-place-fit-report = Anpassungsbericht
core-place-fit-result = Anpassungsergebnis
core-place-worker-message = Nachricht des Hintergrundprozesses
core-wire-run-back = der Rücklauf ist nicht [] oder [Punkt, Abstand]
core-wire-shape = die Profilform ist nicht [Dicke, Stelle, Wölbung, Stelle]
core-wire-unknown-type = unbekannter Typ „{ $kind }“
core-wire-inserted-junction = ein eingefügter Übergang ist nicht [after, x, y]
core-wire-junction = ein Übergang ist nicht [gap, angle, jump, jump], mit oder ohne Größenangabe

## Was die Anpassungsbibliothek sagt (said.rs): ihre Fehler, aus ihrem
## Englisch gelesen.

core-lib-degree-at-least-one = Der Grad muss mindestens 1 sein, ist aber { $degree }.
core-lib-count-above-degree = Die Anzahl der Kontrollpunkte ({ $count }) muss größer als der Grad ({ $degree }) sein.
core-lib-knots-finite = Der Knotenvektor braucht mindestens { $count } endliche Werte.
core-lib-knots-nondecreasing = Der Knotenvektor muss monoton steigend sein.
core-lib-knots-clamped = Der Knotenvektor muss auf [0, 1] eingespannt sein (Grad + 1 Nullen und Einsen).
core-lib-interior-knots-inside = Innere Knoten müssen echt innerhalb von (0, 1) liegen.
core-lib-interior-knot-multiplicity = Die Vielfachheit eines inneren Knotens darf den Grad nicht übersteigen.
core-lib-knots-length = Die Länge des Knotenvektors muss Anzahl der Kontrollpunkte + Grad + 1 sein.
core-lib-section-parameters = Die Parameter müssen zu jedem Abschnitt passen und von 0 bis 1 steigen.
core-lib-chain-parameters = Die Kettenparameter brauchen einen Wert je Punkt, steigend von 0 bis zur Anzahl der Abschnitte; die Punkte des k-ten Abschnitts liegen zwischen k - 1 und k.
core-lib-continuity-order = Die Ordnung der Stetigkeit muss zwischen 0 und 3 liegen.
# $spec ist der angegebene Text in Anführungszeichen.
core-lib-invalid-continuity = Ungültige Stetigkeit { $spec }; etwa G2 oder C1 verwenden.
core-lib-derivative-order = Die Ableitungsordnung { $order } übersteigt den Grad { $degree } des Splines.
core-lib-junction-per-pair = Je zwei aufeinanderfolgende Abschnitte brauchen einen Übergang.
core-lib-junction-order = Übergang { $junction }: Die Ordnung der Stetigkeit übersteigt den Grad.
core-lib-section-end-conditions =
    { $count ->
        [one] Abschnitt { $section } braucht für seine Endbedingungen mindestens { $count } Kontrollpunkt.
       *[other] Abschnitt { $section } braucht für seine Endbedingungen mindestens { $count } Kontrollpunkte.
    }
core-lib-section-no-length = Abschnitt { $section } hat keine Länge: Alle seine Punkte fallen zusammen.
core-lib-section-limit =
    { $count ->
        [one] Abschnitt { $section } braucht für seine Endbedingungen { $count } Kontrollpunkt, mehr als die Obergrenze von { $limit }.
       *[other] Abschnitt { $section } braucht für seine Endbedingungen { $count } Kontrollpunkte, mehr als die Obergrenze von { $limit }.
    }
core-lib-units = Die Einheit muss „mm“, „m“ oder „inch“ sein.
core-lib-export-format = Das Exportformat „{ $format }“ wird nicht unterstützt; .step, .iges oder .dxf verwenden.
core-lib-export-non-finite = Nicht endliche Koordinaten oder Knoten können nicht exportiert werden.
# $name ist der Name der Ebene in Anführungszeichen; $quote ist das Zeichen ".
core-lib-dxf-layer = Ungültiger Name { $name } für eine DXF-Ebene: Er darf weder leer sein noch Steuerzeichen oder eines der Zeichen < > / \ { $quote } : ; ? * | = ` enthalten.
core-lib-no-sections-to-merge = Es gibt keine Abschnitte zum Zusammenfassen.
core-lib-merge-same-degree = Zum Zusammenfassen müssen alle Abschnitte denselben Grad haben.
core-lib-knot-gap = min_knot_gap muss zwischen 0 und 0,5 liegen.
core-lib-section-points = Jeder Abschnitt braucht mindestens zwei endliche Punkte der Form (n, dim).
core-lib-count-per-section = Für jeden Abschnitt wird eine Anzahl von Kontrollpunkten benötigt.
core-lib-count-at-least = Die Anzahl der Kontrollpunkte muss mindestens Grad + 1 sein.
core-lib-smoothing = Das Glättungsgewicht muss endlich und nicht negativ sein.
core-lib-regularization = Die Regularisierung muss endlich und nicht negativ sein.
core-lib-parameterization-exponent = Der Exponent der Parametrisierung muss endlich und nicht negativ sein.
core-lib-max-nfev = max_nfev muss mindestens 1 oder None sein.
core-lib-knot-vector-per-section = Jeder Abschnitt braucht einen Knotenvektor.
core-lib-max-iterations = max_iterations muss mindestens 1 sein.
core-lib-naca-digits = Ein vierstelliger NACA-Code muss vier Ziffern haben.
core-lib-two-points-per-side = Jede Seite braucht mindestens zwei Punkte.
core-lib-nose-at-end = Die Vorderkante liegt an einem Ende; erwartet wird ein Profil (Hinterkante, Vorderkante, Hinterkante).
core-lib-insert-inside = Ein einzufügender Knoten muss echt innerhalb des Parameterbereichs der Kurve liegen.
core-lib-refine-knots = Die Knoten der Verfeinerung müssen jeden Knoten der Kurve enthalten.
core-lib-mix-weights = Die Gewichte müssen endlich und nicht negativ sein und sich zu 1 addieren.
core-lib-mix-no-chains = Zum Mischen wird mindestens eine Kette benötigt.
core-lib-mix-weight-per-chain = Jede Kette braucht ein Gewicht.
core-lib-mix-sections = Alle Ketten brauchen dieselbe Anzahl von Abschnitten, mindestens einen.
core-lib-mix-degree = Alle Abschnitte brauchen denselben Grad.
core-lib-mix-domain = Abschnitt { $section } hat nicht in jeder Kette denselben Parameterbereich.
