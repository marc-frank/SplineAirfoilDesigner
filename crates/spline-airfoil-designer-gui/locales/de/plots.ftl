# SplineAirfoilDesigner: deutsche (de) Texte für Diagramme: Achsentitel, Legenden, Ablesewerte, Hover-Texte, Diagrammbeschriftungen, den Verlauf (Fluent).
#
# Jede Id in dieser Datei beginnt mit "plots-"; Ids sind über alle
# .ftl-Dateien eindeutig (ein Test schlägt bei Wiederholung fehl).
# Textregeln wie in main.ftl.

## Achsentitel (plots.rs, trace.rs)

plots-axis-xc = x/c
plots-axis-x = x
plots-axis-yc = y/c
plots-axis-y = y

## Messgrößen des Krümmungskamms (overlays.rs)

plots-quantity-curvature = Krümmung (κ)
plots-quantity-gradient = Gradient (dκ/ds)
plots-quantity-acceleration = Beschleunigung (d²κ/ds²)
plots-quantity-jerk = Ruck (d³κ/ds³)

## Profildiagramm (plots.rs)

# Die Zoomanzeige neben dem Symbol zum Zurücksetzen; $times ist eine formatierte Zahl.
# Eine Vergrößerung oder Verkleinerung, bei der $times 1 wäre, heißt nur so.
plots-zoomed = Gezoomt
plots-zoomed-in = { $times }-fach vergrößert
plots-zoomed-out = { $times }-fach verkleinert

# Die Legende des Profils: eine Zeile je verwendetem Maßstab.
plots-key-deviation-times = Abweichung { $times }-fach überhöht
plots-key-deviation-tolerance = Abweichung bezogen auf die Toleranz: Die Toleranzlinie liegt bei { $tolerance }
plots-key-deviation-largest = Abweichung bezogen auf ihr Maximum { $deviation }
# $law ist compressed oder linear; $scale ist automatic oder fixed.
plots-key-comb =
    { $law ->
        [compressed] Krümmungskamm gestaucht
       *[linear] Krümmungskamm linear
    }, { $scale ->
        [automatic] automatischer Maßstab
       *[fixed] fester Maßstab { $height }
    }

# Ein Datenpunkt unter dem Mauszeiger; $side ist outside, inside oder on.
plots-point-readout = Punkt { $point }: x { $x }, y { $y }
plots-point-readout-deviation =
    Punkt { $point }: x { $x }, y { $y }. Abweichung { $deviation }, { $side ->
        [outside] außerhalb der Kurve
        [inside] innerhalb der Kurve
       *[on] auf der Kurve
    }

## Konvergenzdiagramm und Formdiagramm (plots.rs)

# Wie ein Diagramm für Bildschirmleser heißt, nach seinen Achsen: „RMS-Fehler über Auswertungen“.
plots-chart-name = { $y } über { $x }
plots-loss-evaluations = Auswertungen
plots-loss-time = Zeit (s)
plots-loss-rms-error = RMS-Fehler
# An der Stelle des Konvergenzdiagramms: bei einer laufenden Anpassung,
# deren Schritte die Live-Vorschau noch nicht gezeichnet hat, und bei einer
# Anpassung ohne Aufzeichnung ihrer Schritte.
plots-loss-hint-fitting = Die Schritte werden mit der Live-Vorschau gezeichnet, spätestens am Ende der Anpassung
plots-loss-hint-none = Zu dieser Anpassung sind keine Schritte aufgezeichnet
# Die Beschriftung der besten Anpassung im Plan einer Parametervariation.
plots-best-label = kleinste RMS-Abweichung
plots-shape-thickness = Dicke
plots-shape-camber = Wölbung
plots-shape-x = Profiltiefe (%)
plots-shape-y = Prozent der Profiltiefe

## Verlauf (trace.rs)

plots-trace-not-fitted = Das Profil anpassen, um die Abweichung jedes Punkts entlang der Kontur zu messen.
# Das Profil hat Läufe, aber keiner wird angezeigt.
plots-trace-no-run = Einen Lauf auswählen oder das Profil anpassen, um die Abweichung jedes Punkts entlang der Kontur zu messen.
plots-trace-mix = Eine Mischung wird nicht an Punkte angepasst und hat daher keine Abweichung.
plots-trace-failed = Die Anpassung ist fehlgeschlagen, daher gibt es nichts zu messen.
plots-trace-data-curvature = Auch die Krümmung der Datenpunkte selbst im Verlauf einblenden
plots-trace-show-on-profile = Diese Stelle im Profil anzeigen
plots-trace-whole-outline = Ganze Kontur
plots-trace-upper-side = Oberseite
plots-trace-nose = Nase
plots-trace-lower-side = Unterseite
plots-trace-compressed-scale = Gestauchte Skala
plots-trace-outside = außen
plots-trace-inside = innen
plots-trace-deviation = Abweichung
plots-trace-deviation-last-step = Abweichung des letzten Schritts
plots-trace-deviation-tip = Abweichung jedes Datenpunkts von der Kurve entlang der Kontur: nach oben, wenn der Punkt außerhalb der Kurve liegt, nach unten, wenn er innerhalb liegt.
# While a fit runs: the largest deviation of the step drawn.
plots-trace-largest = Größte Abweichung { $deviation }
plots-trace-legend-rounding = Datenrundung { $rounding }
plots-trace-legend-tolerance = Toleranz { $tolerance }
plots-trace-legend-rms = RMS-Abweichung { $deviation }
plots-trace-legend-rms-tolerance = RMS-Toleranz { $tolerance }
# Die Marke des ungünstigsten Ausschlags.
plots-trace-worst-tag = { $deviation } bei x { $x }
# Die Anzeige der Haarlinie: die Stelle ($side ist upper, lower, nose oder
# none), dann ihre Werte nach einem Doppelpunkt.
plots-trace-place =
    { $side ->
        [upper] x { $x }, Oberseite
        [lower] x { $x }, Unterseite
        [nose] x { $x }, Nase
       *[none] x { $x }
    }
plots-trace-readout-deviation = Abweichung { $value }

## Berichtsspalte (report.rs)

plots-loss-x-axis = x-Achse
plots-loss-log-scale = Logarithmisch
plots-loss-x-evaluations = Auswertungen
plots-loss-x-time = Zeit
plots-loss-log-none = Keine
plots-loss-log-x = X
plots-loss-log-y = Y
plots-loss-log-both = Beide

plots-group-deviation = Abweichung
plots-group-fairness = Strakqualität
plots-group-junctions = Übergänge
plots-group-curve = Kurve
plots-group-shape = Form
plots-group-solver = Löser
plots-group-search = Suche

plots-yes = ja
plots-no = nein
plots-not-counted = nicht gezählt

plots-copied-report = Bericht kopiert

# Wo eine Stelle liegt; $side ist upper, lower oder nose.
plots-place-at =
    { $side ->
        [upper] bei x { $x }, Oberseite
        [lower] bei x { $x }, Unterseite
       *[nose] an der Nase
    }
plots-place-near =
    { $side ->
        [upper] nahe x { $x }, Oberseite
        [lower] nahe x { $x }, Unterseite
       *[nose] nahe der Nase
    }

# Ein Sprung an einem Übergang, den die angepasste Stetigkeit ausschließt, oder
# die einer Mischung, die nicht angepasst wurde ($mix: yes).
plots-caution-curvature =
    { $mix ->
        [yes] { $continuity }-stetig verbunden, aber die Krümmung springt hier um { $jump }.
       *[no] { $continuity }-stetig angepasst, aber die Krümmung springt hier um { $jump }.
    }
plots-caution-curvature-slope =
    { $mix ->
        [yes] { $continuity }-stetig verbunden, aber die Krümmungsänderung dκ/ds springt hier um { $jump }.
       *[no] { $continuity }-stetig angepasst, aber die Krümmungsänderung dκ/ds springt hier um { $jump }.
    }

# Der Hinweis „An Kurve ausrichten“; $case sagt, was an der Sehne abweicht.
plots-align-to-curve-tip = Diesen Lauf samt Kurve und Daten so transformieren, dass die Nase der angepassten Kurve bei (0, 0) und ihre Hinterkante bei (1, 0) liegt. Andere Läufe und die Punkte des Profils bleiben unverändert.
# $to: data oder curve.
plots-shown-aligned = { $to ->
        [data] An seinen Daten ausgerichtet: Vorderkante bei (0, 0), Hinterkante bei (1, 0). Die Punkte des Profils bleiben unverändert; dieser Lauf zeigt sie transformiert.
       *[curve] An seiner Kurve ausgerichtet. Die Punkte des Profils bleiben unverändert; dieser Lauf zeigt sie mit ihr transformiert.
    }
plots-revert = Zurücksetzen
# $length in plots-chord-off: um wie viel die Sehne von 1 abweicht.
plots-chord-length-off = { $way ->
        [short] { $length } zu kurz
       *[long] { $length } zu lang
    }
plots-chord-off =
    { $case ->
        [nose] Bei der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt. An Kurve ausrichten transformiert nur diesen Lauf.
        [angle] Bei der angepassten Kurve ist die Sehne um { $angle } Grad gegen die Waagerechte geneigt. An Kurve ausrichten transformiert nur diesen Lauf.
        [length] Bei der angepassten Kurve ist die Sehne { $length }. An Kurve ausrichten transformiert nur diesen Lauf.
        [angle-length] Bei der angepassten Kurve ist die Sehne um { $angle } Grad geneigt und { $length }. An Kurve ausrichten transformiert nur diesen Lauf.
        [nose-angle] Bei der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt und die Sehne ist um { $angle } Grad geneigt. An Kurve ausrichten transformiert nur diesen Lauf.
        [nose-length] Bei der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt und die Sehne ist { $length }. An Kurve ausrichten transformiert nur diesen Lauf.
       *[all] Bei der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt, die Sehne ist um { $angle } Grad geneigt und { $length }. An Kurve ausrichten transformiert nur diesen Lauf.
    }
# Das Meldungsprotokoll nach „An Kurve ausrichten“.
plots-run-aligned = Lauf { $run } an seiner angepassten Kurve ausgerichtet (vorher: Nase { $nose } von (0, 0) entfernt, Sehne um { $angle } Grad gegen die Waagerechte geneigt und { $length } lang).

# Was eine Toleranzsuche beendet hat, aus ihrer gespeicherten (englischen) Meldung.
plots-search-stopped-after-fits =
    { $count ->
        [one] Die Suche endete nach { $count } Anpassung.
       *[other] Die Suche endete nach { $count } Anpassungen.
    }
plots-search-stopped-after = Die Suche endete nach { $fits }.
plots-search-reason-section-limit = Mehr als { $count } Kontrollpunkte lassen die Punkte eines Abschnitts nicht zu.
plots-search-reason-limit = Die nächste Verfeinerung erfordert mehr Kontrollpunkte, als die Obergrenze zulässt ({ $limit }).

# Hinweise zum angezeigten Lauf und ihre Aktionen.
plots-fit-again = Erneut anpassen
plots-notice-cancelled = „Erneut anpassen“ startet die Anpassung mit diesen Einstellungen von vorn.
plots-notice-below-rounding =
    { $decimals ->
        [one] Die Toleranz { $tolerance } liegt unter der Rundung der Datei auf { $decimals } Nachkommastelle ({ $rounding }): Eine so eng anliegende Kurve folgt der Rundung, nicht dem Profil.
       *[other] Die Toleranz { $tolerance } liegt unter der Rundung der Datei auf { $decimals } Nachkommastellen ({ $rounding }): Eine so eng anliegende Kurve folgt der Rundung, nicht dem Profil.
    }
plots-use-auto-tolerance = Automatische Toleranz verwenden, { $tolerance }
# $off ist max-near (mit $place), max oder rms; bei einer Suche auch back
# (mit $place): Ihre Anpassung läuft um $deviation auf sich selbst zurück.
plots-notice-search-missed =
    Suche { $search } hat die Toleranz { $tolerance } nicht erreicht. Ihre genaueste Anpassung ({ $counts } Kontrollpunkte) { $off ->
        [back] läuft um { $deviation } auf sich selbst zurück ({ $place })
        [max-near] weicht um { $deviation } ab ({ $place })
        [max] weicht um { $deviation } ab
       *[rms] hat eine RMS-Abweichung von { $deviation }
    }.
plots-notice-fit-missed =
    Diese Anpassung hat die Toleranz { $tolerance } nicht erreicht: Mit { $counts } Kontrollpunkten { $off ->
        [max-near] weicht sie um { $deviation } ab ({ $place })
        [max] weicht sie um { $deviation } ab
       *[rms] hat sie eine RMS-Abweichung von { $deviation }
    }.
plots-show-point = Punkt anzeigen
plots-use-tolerance = { $tolerance } als Toleranz verwenden
plots-status-tolerance-set = Toleranz auf { $tolerance } gesetzt: für einen Lauf innerhalb dieser Toleranz erneut anpassen (Strg+Eingabe)
plots-status-tolerance-auto = Toleranz auf „Automatisch“ gesetzt ({ $tolerance }): für einen Lauf innerhalb dieser Toleranz erneut anpassen (Strg+Eingabe)

# Das Ergebnis: seine Kurzform und sein Satz. $metric ist max-at (mit
# $place), max oder rms, bei verfehlter Toleranz auch back (mit $place):
# Die Kurve läuft um $deviation auf sich selbst zurück.
# -and-not-converged folgt auf beide, wenn die Anpassung nicht
# konvergierte. $case des einfachen Ergebnisses ist plain, at,
# rounded oder at-rounded.
plots-verdict-failed = Fehlgeschlagen
plots-verdict-failed-full = Die Anpassung ist fehlgeschlagen: { $reason }.
plots-verdict-no-deviation = Die Anpassung ist fehlgeschlagen: Ihre Kurve hat keine endliche Abweichung von den Punkten.
plots-verdict-cancelled = Abgebrochen
plots-verdict-cancelled-full =
    { $count ->
        [one] Nach { $count } Auswertung abgebrochen: der letzte Schritt, keine abgeschlossene Anpassung.
       *[other] Nach { $count } Auswertungen abgebrochen: der letzte Schritt, keine abgeschlossene Anpassung.
    }
plots-verdict-within = Innerhalb von { $tolerance }
plots-verdict-within-full =
    { $metric ->
        [max-at] Innerhalb der Toleranz { $tolerance }: maximale Abweichung { $deviation } { $place }.
        [max] Innerhalb der Toleranz { $tolerance }: maximale Abweichung { $deviation }.
       *[rms] Innerhalb der RMS-Toleranz { $tolerance }: RMS-Abweichung { $deviation }.
    }
plots-verdict-missed = { $tolerance } verfehlt: { $deviation }
# Das Wort der Titelzeile, wo { plots-verdict-missed } nicht passt.
plots-verdict-missed-shortest = Verfehlt
plots-verdict-missed-full =
    { $metric ->
        [max-at] Toleranz { $tolerance } verfehlt: maximale Abweichung { $deviation } { $place }.
        [max] Toleranz { $tolerance } verfehlt: maximale Abweichung { $deviation }.
        [back] Toleranz { $tolerance } verfehlt: Die Kurve läuft um { $deviation } auf sich selbst zurück ({ $place }).
       *[rms] RMS-Toleranz { $tolerance } verfehlt: RMS-Abweichung { $deviation }.
    }
plots-verdict-and-not-converged = { $verdict }, nicht konvergiert
plots-verdict-and-not-converged-full = Der Löser hat vor der Konvergenz angehalten.
plots-verdict-not-converged = Nicht konvergiert
plots-verdict-not-converged-full = Der Löser hat vor der Konvergenz angehalten: maximale Abweichung { $deviation }.
plots-verdict-max = Maximale Abweichung { $deviation }
plots-verdict-max-full =
    { $case ->
        [at] Maximale Abweichung { $deviation } { $place }.
        [rounded] Maximale Abweichung { $deviation }; allein die Rundung verschiebt die Punkte um bis zu { $rounding }.
        [at-rounded] Maximale Abweichung { $deviation } { $place }; allein die Rundung verschiebt die Punkte um bis zu { $rounding }.
       *[plain] Maximale Abweichung { $deviation }.
    }

# Der Titel des Berichts und was der Lauf ist; $metric ist max oder rms.
plots-report-fitting = Anpassung läuft
plots-report-fitting-what = Der Bericht dieser Anpassung erscheint, sobald sie abgeschlossen ist.
plots-report-empty = Hier erscheint der Bericht der angezeigten Anpassung: wie genau sie den Punkten folgt, ihre Strakqualität und ihre Profilform.
# $runs: die Läufe des Projekts.
plots-report-empty-airfoil = Hier erscheint der Bericht der angezeigten Anpassung: wie genau sie den Punkten folgt, ihre Strakqualität und ihre Profilform. { $runs ->
        [0] Das Profil anpassen (Strg+Eingabe)
       *[other] Das Profil anpassen (Strg+Eingabe) oder einen Lauf auswählen
    }.
plots-report-title-search = Suche { $search }
plots-report-title-run = Lauf { $run }
plots-report-title-fit = Anpassung
# $fewer: yes, wenn das Projekt die Anpassung der Suche mit einem Kontrollpunkt
# weniger enthält, die die Toleranz verfehlt hat.
plots-what-search-ended =
    Toleranzsuche { $search } endete mit dieser Anpassung, bei der { $metric ->
        [rms] die RMS-Abweichung
       *[max] jeder Punkt
    } innerhalb der Toleranz { $tolerance } bleibt{ $fewer ->
        [yes] ; mit einem Kontrollpunkt weniger wird sie verfehlt.
       *[no] .
    }
plots-what-search-cancelled = Toleranzsuche { $search } wurde bei dieser Anpassung abgebrochen.
plots-what-search-cancelled-fewest = Toleranzsuche { $search } wurde abgebrochen. Von ihren abgeschlossenen Anpassungen hat diese die wenigsten Kontrollpunkte innerhalb von { $tolerance }.
plots-what-search-cancelled-closest = Toleranzsuche { $search } wurde abgebrochen. Von ihren abgeschlossenen Anpassungen kommt diese { $tolerance } am nächsten.
plots-what-search-not-reached = Die genaueste Anpassung der Toleranzsuche { $search }, die { $tolerance } nicht erreicht hat.
plots-what-search-one-of = Eine der Anpassungen der Toleranzsuche { $search }: { $counts } Kontrollpunkte.
plots-what-tolerance-fit =
    { $metric ->
        [rms] Eine Anpassung mit Toleranzvorgabe: { $counts } Kontrollpunkte, mit denen die RMS-Abweichung innerhalb von { $tolerance } bleibt.
       *[max] Eine Anpassung mit Toleranzvorgabe: { $counts } Kontrollpunkte, mit denen jeder Punkt innerhalb von { $tolerance } bleibt.
    }
# Dasselbe von einer Anpassung, die ihre Toleranz nicht einhält.
plots-what-tolerance-fit-missed = Eine Anpassung mit Toleranzvorgabe { $tolerance }: { $counts } Kontrollpunkte.
plots-what-fixed-count-fit = Eine Anpassung mit fester Anzahl von { $counts } Kontrollpunkten.
# Eine gespeicherte Mischung ($parts: die Profile mit dem größten Gewicht; $more: wie viele weitere).
plots-what-mix = Eine Mischung von { $airfoils ->
        [one] { $airfoils } Profil
       *[other] { $airfoils } Profilen
    }, { $counts } Kontrollpunkte: { $more ->
        [0] { $parts }.
        [one] { $parts } und { $more } weiteres.
       *[other] { $parts } und { $more } weitere.
    }
plots-adjust-mix-tip = Diese Mischung mit ihren Profilen, Gewichten und Sperren in der Ansicht „Mischung“ öffnen, um sie zu ändern

# Die Angaben der Gruppen und ihre Zusammenfassungen.
plots-fact-evaluations = Auswertungen
plots-fact-rms-error = RMS-Fehler
plots-fact-time = Rechenzeit
plots-fact-max-deviation = Maximale Abweichung
plots-fact-rms-deviation = RMS-Abweichung
plots-fact-max-per-section = Maximum je Abschnitt
plots-fact-tolerance = Toleranz
plots-fact-rms-tolerance = RMS-Toleranz
plots-tolerance-met = { $tolerance }, eingehalten
plots-tolerance-not-met = { $tolerance }, nicht eingehalten
plots-fact-rounding = Datenrundung
plots-fact-runs-back = Läuft zurück
plots-runs-back-after = nach dem Punkt { $place }
plots-caution-runs-back = Zwischen zwei benachbarten Punkten läuft die Kurve auf sich selbst zurück, um { $distance } der Profiltiefe, was die Abweichung an den Punkten nicht zeigt. Weniger Kontrollpunkte oder mehr Glättung halten sie auf dem Lauf ihrer Punkte.
plots-fact-rounding-tip = Der größte Fehler, den allein die Rundung der Punkte verursacht
plots-rounding-decimals =
    { $decimals ->
        [one] { $rounding }, { $decimals } Nachkommastelle
       *[other] { $rounding }, { $decimals } Nachkommastellen
    }
plots-rounding-tolerance-below = die Toleranz { $tolerance } liegt darunter
plots-deviation-summary = maximal { $deviation }

plots-fact-curvature-extrema = Extrema der Krümmung
plots-fact-inflections = Wendepunkte
plots-fact-max-curvature = Maximale Krümmung
plots-fact-roughness = Rauheit ∫(dκ/ds)² ds
plots-fairness-summary =
    { $extrema ->
        [one] { $extrema } Extremum
       *[other] { $extrema } Extrema
    }, { $inflections ->
        [one] { $inflections } Wendepunkt
       *[other] { $inflections } Wendepunkte
    }
plots-fairness-summary-uncounted =
    { $extrema ->
        [one] { $extrema } Extremum
       *[other] { $extrema } Extrema
    }, Wendepunkte nicht gezählt

# Der Block eines Übergangs; $place ist „an der Nase“, „bei x 0,300, Oberseite“
# (plots-place-at) oder seine Nummer.
plots-junction-head = Übergang { $place }
# $mix: yes bei einer Mischung, die nicht angepasst wurde.
plots-junction-head-fitted =
    { $mix ->
        [yes] Übergang { $place }, { $continuity }-stetig
       *[no] Übergang { $place }, { $continuity }-stetig angepasst
    }
plots-junction-caution = Übergang { $place }: { $caution }
plots-fact-gap = Spalt
plots-fact-tangent-angle = Tangentenwinkel
plots-fact-curvature-jump = Δκ
plots-fact-curvature-slope-jump = Δ dκ/ds
# Der Kopf der Gruppe Übergänge: wie viele und wie angepasst ($fitted: yes, mix
# bei einer Mischung, die nicht angepasst wurde, oder no bei unbekannter Stetigkeit).
plots-junctions-summary =
    { $fitted ->
        [yes]
            { $count ->
                [one] { $count } Übergang
               *[other] { $count } Übergänge
            }, { $continuity }-stetig angepasst
        [mix]
            { $count ->
                [one] { $count } Übergang
               *[other] { $count } Übergänge
            }, { $continuity }-stetig
       *[no]
            { $count ->
                [one] { $count } Übergang
               *[other] { $count } Übergänge
            }
    }
# Ein einzelner Übergang, der springt.
plots-junctions-summary-jumps =
    { $fitted ->
        [yes] { $count } Übergang, { $continuity }-stetig angepasst, mit Sprung
        [mix] { $count } Übergang, { $continuity }-stetig, mit Sprung
       *[no] { $count } Übergang, mit Sprung
    }
# Mehrere Übergänge, von denen $jumped einen Sprung haben.
plots-junctions-summary-some-jump =
    { $fitted ->
        [yes]
            { $count } Übergänge, { $continuity }-stetig angepasst; { $jumped } mit Sprung
        [mix]
            { $count } Übergänge, { $continuity }-stetig; { $jumped } mit Sprung
       *[no]
            { $count } Übergänge; { $jumped } mit Sprung
    }

plots-fact-optimizer = Optimierer
plots-fact-degree = Grad
plots-fact-control-points = Kontrollpunkte
plots-in-the-chain = { $count } in der Kette
plots-fact-interior-knots = Innere Knoten
# Wo die Kurve einer gespeicherten Mischung liegt: ihre Nase sowie Länge und Winkel ihrer Sehne.
plots-fact-nose = Nase
plots-nose-at = x { $x }, y { $y }
plots-fact-chord-length = Sehnenlänge
plots-fact-chord-angle = Sehnenwinkel
plots-fact-g0-at-corners = G0 an Ecken
plots-fact-smoothing = Glättung
plots-curve-summary = Grad { $degree }, { $counts }
plots-curve-summary-optimizer = { $optimizer }, Grad { $degree }, { $counts }

plots-fact-max-thickness = Maximale Dicke
plots-fact-max-camber = Maximale Wölbung
plots-fact-leading-edge-radius = Nasenradius
plots-at-chord = { $value } % bei { $x } % der Profiltiefe
plots-shape-summary = { $thickness } % Dicke bei { $x } %, { $camber } % Wölbung

plots-fact-fits = Anpassungen
plots-fact-converged = Konvergiert
plots-solver-lead =
    { $evaluations ->
        [one] { $evaluations } Auswertung
       *[other] { $evaluations } Auswertungen
    }, { $converged ->
        [yes] konvergiert
       *[no] nicht konvergiert
    }
plots-solver-lead-optimizer =
    { $optimizer }, { $evaluations ->
        [one] { $evaluations } Auswertung
       *[other] { $evaluations } Auswertungen
    }, { $converged ->
        [yes] konvergiert
       *[no] nicht konvergiert
    }
