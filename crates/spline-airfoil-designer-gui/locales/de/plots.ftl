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
plots-zoomed-in = { $times }-fach vergrößert
plots-zoomed-out = { $times }-fach verkleinert

# Die Legende des Profils: eine Zeile je verwendetem Maßstab.
plots-key-deviation-times = Abweichung { $times }-fach überhöht
plots-key-deviation-tolerance = Abweichung bezogen auf die Toleranz: Die Toleranzlinie liegt bei { $tolerance }
plots-key-deviation-largest = Abweichung bezogen auf die größte, { $deviation }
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

plots-loss-iterations = Iterationen
plots-loss-time = Zeit (s)
plots-loss-rms-error = RMS-Fehler
# Die Beschriftung der besten Anpassung im Plan einer Parametervariation.
plots-best-label = geringste RMS-Abweichung
plots-shape-thickness = Dicke
plots-shape-camber = Wölbung
plots-shape-x = Profiltiefe (%)
plots-shape-y = Prozent der Profiltiefe

## Verlauf (trace.rs)

plots-trace-not-fitted = Profil anpassen, um die Abweichung jedes Punkts entlang der Kontur zu messen.
plots-trace-failed = Die Anpassung ist fehlgeschlagen, daher gibt es nichts zu messen.
plots-trace-data-curvature = Zusätzlich die eigene Krümmung jedes Punkts im Verlauf anzeigen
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
plots-trace-deviation-tip = Abweichung jedes Datenpunkts von der Kurve entlang der Kontur: nach oben für einen Punkt außerhalb der Kurve, nach unten für einen innerhalb.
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
plots-loss-log-scale = Logarithmische Skala
plots-loss-x-iterations = Iterationen
plots-loss-x-time = Zeit
plots-loss-log-none = Keine
plots-loss-log-x = X
plots-loss-log-y = Y
plots-loss-log-both = Beide

plots-group-deviation = Abweichung
plots-group-fairness = Strakqualität
plots-group-junctions = Übergänge
plots-group-curve = Kurve
plots-group-shape = Profilform
plots-group-solver = Löser
plots-group-search = Suche

plots-yes = ja
plots-no = nein
plots-not-counted = nicht gezählt

# Der Titel, unter dem der Bericht kopiert wird, wenn sein Profil weder Datei noch Namen hat.
plots-fit-report = Anpassungsbericht
plots-copied-report = Anpassungsbericht kopiert
plots-copy-report-failed = Anpassungsbericht konnte nicht kopiert werden: { $reason }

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

# Ein Sprung an einem Übergang, den die angepasste Stetigkeit ausschließt.
plots-caution-curvature = { $continuity }-stetig angepasst, aber die Krümmung springt hier um { $jump }.
plots-caution-curvature-slope = { $continuity }-stetig angepasst, aber die Krümmungsänderung, dκ/ds, springt hier um { $jump }.

# Der Hinweis „An Kurve normieren und ausrichten“; $case sagt, was an der Sehne abweicht.
plots-normalize-and-align = An Kurve normieren und ausrichten
plots-normalize-and-align-tip = Diesen Lauf mit seiner Kurve und seinen Daten gemeinsam transformieren, sodass die Nase der angepassten Kurve auf (0, 0) und ihre Hinterkante auf (1, 0) liegt. Andere Läufe und die Punkte des Profils bleiben unverändert.
plots-shown-transformed = An der angepassten Kurve normiert und ausgerichtet. Die Punkte des Profils sind unverändert; dieser Lauf zeigt sie mit ihm verschoben.
plots-revert = Zurücksetzen
plots-revert-tip = Diesen Lauf wie angepasst zeigen, auf den unveränderten Punkten des Profils.
plots-chord-off =
    { $case ->
        [nose] Auf der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt. Das verschiebt nur diesen Lauf.
        [angle] Auf der angepassten Kurve ist die Sehne um { $angle } Grad gegen die Waagerechte geneigt. Das verschiebt nur diesen Lauf.
        [length] Auf der angepassten Kurve beträgt die Profiltiefe { $length }. Das verschiebt nur diesen Lauf.
        [angle-length] Auf der angepassten Kurve ist die Sehne um { $angle } Grad gegen die Waagerechte geneigt, und die Profiltiefe beträgt { $length }. Das verschiebt nur diesen Lauf.
        [nose-angle] Auf der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt, und die Sehne ist um { $angle } Grad gegen die Waagerechte geneigt. Das verschiebt nur diesen Lauf.
        [nose-length] Auf der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt, und die Profiltiefe beträgt { $length }. Das verschiebt nur diesen Lauf.
       *[all] Auf der angepassten Kurve liegt die Nase { $nose } von (0, 0) entfernt, die Sehne ist um { $angle } Grad gegen die Waagerechte geneigt, und die Profiltiefe beträgt { $length }. Das verschiebt nur diesen Lauf.
    }
# Das Meldungsprotokoll nach „An Kurve normieren und ausrichten“.
plots-transformed = Lauf { $run } an seiner angepassten Kurve normiert und ausgerichtet (vorher: Nase { $nose } von (0, 0) entfernt, Sehne um { $angle } Grad gegen die Waagerechte geneigt, Profiltiefe { $length }).

# Was eine Toleranzsuche beendet hat, aus ihrer gespeicherten (englischen) Meldung.
plots-search-stopped-after-fits =
    { $count ->
        [one] Die Suche endete nach { $count } Anpassung.
       *[other] Die Suche endete nach { $count } Anpassungen.
    }
plots-search-stopped-after = Die Suche endete nach { $fits }.
plots-search-reason-section-limit =
    { $count ->
        [one] Mehr als { $count } Kontrollpunkt lassen die Punkte eines Abschnitts nicht zu.
       *[other] Mehr als { $count } Kontrollpunkte lassen die Punkte eines Abschnitts nicht zu.
    }
plots-search-reason-limit = Die nächste Verfeinerung braucht mehr Kontrollpunkte, als die Grenze zulässt ({ $limit }).
plots-search-reason-knot-spacing = Die ungünstigsten Segmente sind so schmal, wie der Knotenabstand { $spacing } zulässt.
plots-search-reason-no-refinement = Kein Segment lässt sich weiter verfeinern.
plots-search-reason-max-iterations = Toleranz innerhalb von max_iterations nicht erreicht.

# Hinweise zum angezeigten Lauf und ihre Aktionen.
plots-fit-again = Erneut anpassen
plots-notice-cancelled = „Erneut anpassen“ führt diese Einstellungen von Anfang an aus.
plots-notice-below-rounding =
    { $decimals ->
        [one] Die Toleranz { $tolerance } liegt unter der Rundung der { $decimals } Nachkommastelle der Datei ({ $rounding }): Eine so nahe Kurve folgt der Rundung, nicht dem Profil.
       *[other] Die Toleranz { $tolerance } liegt unter der Rundung der { $decimals } Nachkommastellen der Datei ({ $rounding }): Eine so nahe Kurve folgt der Rundung, nicht dem Profil.
    }
plots-use-auto-tolerance = Automatische Toleranz verwenden
# $off ist max-near (mit $place), max oder rms.
plots-notice-search-missed =
    Suche { $search } hat die Toleranz { $tolerance } nicht erreicht. Die Anpassung, mit der sie endete ({ $counts } Kontrollpunkte), { $off ->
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
plots-status-tolerance-set = Die Toleranz ist { $tolerance }: für den Lauf innerhalb dieser Toleranz erneut anpassen (Strg+Eingabe)
plots-status-tolerance-auto = Die Toleranz ist automatisch, { $tolerance }: für den Lauf innerhalb dieser Toleranz erneut anpassen (Strg+Eingabe)

# Das Ergebnis: seine Kurzform und sein Satz. $metric ist max-at (mit
# $place), max oder rms; $case des einfachen Ergebnisses ist plain, at,
# rounded oder at-rounded.
plots-verdict-failed = Fehlgeschlagen
plots-verdict-failed-full = Die Anpassung ist fehlgeschlagen: { $reason }.
plots-verdict-cancelled = Abgebrochen
plots-verdict-cancelled-full =
    { $count ->
        [one] Nach { $count } Auswertung abgebrochen: der letzte Schritt, keine abgeschlossene Anpassung.
       *[other] Nach { $count } Auswertungen abgebrochen: der letzte Schritt, keine abgeschlossene Anpassung.
    }
plots-verdict-within = Innerhalb { $tolerance }
plots-verdict-within-full =
    { $metric ->
        [max-at] Innerhalb der Toleranz { $tolerance }: maximale Abweichung { $deviation } { $place }.
        [max] Innerhalb der Toleranz { $tolerance }: maximale Abweichung { $deviation }.
       *[rms] Innerhalb der RMS-Toleranz { $tolerance }: RMS-Abweichung { $deviation }.
    }
plots-verdict-missed = { $tolerance } verfehlt: { $deviation }
plots-verdict-missed-full =
    { $metric ->
        [max-at] Toleranz { $tolerance } verfehlt: maximale Abweichung { $deviation } { $place }.
        [max] Toleranz { $tolerance } verfehlt: maximale Abweichung { $deviation }.
       *[rms] RMS-Toleranz { $tolerance } verfehlt: RMS-Abweichung { $deviation }.
    }
plots-verdict-not-converged = Nicht konvergiert
plots-verdict-not-converged-full = Der Löser hat vor der Konvergenz angehalten: maximale Abweichung { $deviation }.
plots-verdict-max = Maximale Abweichung { $deviation }
plots-verdict-max-full =
    { $case ->
        [at] Maximale Abweichung { $deviation } { $place }.
        [rounded] Maximale Abweichung { $deviation }; die Punkte sind auf { $rounding } gerundet.
        [at-rounded] Maximale Abweichung { $deviation } { $place }; die Punkte sind auf { $rounding } gerundet.
       *[plain] Maximale Abweichung { $deviation }.
    }

# Der Titel des Berichts und was der Lauf ist; $metric ist max oder rms.
plots-report-fitting = Anpassung läuft
plots-report-fitting-what = Der Bericht dieser Anpassung erscheint, sobald sie abgeschlossen ist.
plots-report-empty = Hier erscheint der Bericht der angezeigten Anpassung: wie nah sie an den Punkten bleibt, wie gut ihre Strakqualität ist und welche Profilform sie hat.
plots-report-empty-airfoil = Hier erscheint der Bericht der angezeigten Anpassung: wie nah sie an den Punkten bleibt, wie gut ihre Strakqualität ist und welche Profilform sie hat. Profil anpassen (Strg+Eingabe) oder einen Lauf auswählen.
plots-report-title-search = Suche { $search }
plots-report-title-run = Lauf { $run }
plots-report-title-fit = Anpassung
plots-what-search-ended =
    { $metric ->
        [rms] Toleranzsuche { $search } endete mit dieser Anpassung: die wenigsten Kontrollpunkte, die die RMS-Abweichung innerhalb von { $tolerance } halten.
       *[max] Toleranzsuche { $search } endete mit dieser Anpassung: die wenigsten Kontrollpunkte, die jeden Punkt innerhalb von { $tolerance } halten.
    }
plots-what-search-cancelled = Toleranzsuche { $search } wurde bei dieser Anpassung abgebrochen.
plots-what-search-not-reached = Toleranzsuche { $search } endete mit dieser Anpassung, ohne { $tolerance } zu erreichen.
plots-what-search-one-of = Eine der Anpassungen der Toleranzsuche { $search }: { $counts } Kontrollpunkte.
plots-what-tolerance-fit =
    { $metric ->
        [rms] Eine Toleranzanpassung mit { $counts } Kontrollpunkten, die die RMS-Abweichung innerhalb von { $tolerance } halten.
       *[max] Eine Toleranzanpassung mit { $counts } Kontrollpunkten, die jeden Punkt innerhalb von { $tolerance } halten.
    }
plots-what-fixed-count-fit = Eine Anpassung mit fester Anzahl von { $counts } Kontrollpunkten.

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
plots-fact-rounding = Rundung der Daten
plots-fact-rounding-tip = Der größte Fehler, den allein die Rundung der Punkte verursacht
plots-rounding-decimals =
    { $decimals ->
        [one] { $rounding }, { $decimals } Nachkommastelle
       *[other] { $rounding }, { $decimals } Nachkommastellen
    }
plots-rounding-tolerance-below = die Toleranz { $tolerance } liegt darunter
plots-deviation-summary = maximal { $deviation }

plots-fact-curvature-extrema = Krümmungsextrema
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
plots-junction-head-fitted = Übergang { $place }, { $continuity }-stetig angepasst
plots-junction-caution = Übergang { $place }: { $caution }
plots-fact-gap = Spalt
plots-fact-tangent-angle = Tangentenwinkel
plots-fact-curvature-jump = Δκ
plots-fact-curvature-slope-jump = Δ dκ/ds
# Der Kopf der Gruppe Übergänge: wie viele und wie angepasst.
plots-junctions-summary =
    { $fitted ->
        [yes]
            { $count ->
                [one] { $count } Übergang
               *[other] { $count } Übergänge
            }, angepasst mit { $continuity }
       *[no]
            { $count ->
                [one] { $count } Übergang
               *[other] { $count } Übergänge
            }
    }
# Ein einzelner Übergang, der springt.
plots-junctions-summary-jumps =
    { $fitted ->
        [yes] { $count } Übergang, angepasst mit { $continuity }, springt
       *[no] { $count } Übergang, springt
    }
# Mehrere Übergänge, von denen $jumped springen.
plots-junctions-summary-some-jump =
    { $fitted ->
        [yes]
            { $count } Übergänge, angepasst mit { $continuity }; { $jumped ->
                [one] { $jumped } springt
               *[other] { $jumped } springen
            }
       *[no]
            { $count } Übergänge; { $jumped ->
                [one] { $jumped } springt
               *[other] { $jumped } springen
            }
    }

plots-fact-optimizer = Optimierer
plots-fact-degree = Grad
plots-fact-control-points = Kontrollpunkte
plots-in-the-chain = { $count } in der Kette
plots-fact-interior-knots = Innere Knoten
plots-fact-continuity = Stetigkeit
plots-fact-g0-at-corners = G0 an Ecken
plots-fact-smoothing = Glättung
plots-curve-summary = Grad { $degree }, { $counts }
plots-curve-summary-optimizer = { $optimizer }, Grad { $degree }, { $counts }

plots-fact-max-thickness = Maximale Dicke
plots-fact-max-camber = Maximale Wölbung
plots-fact-leading-edge-radius = Nasenradius
plots-at-chord = { $value } % bei { $x } % der Profiltiefe
plots-shape-summary = { $thickness } % dick bei { $x } %, { $camber } % Wölbung

plots-fact-fits = Anpassungen
plots-fact-iterations = Iterationen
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
