# SplineAirfoilDesigner: deutsche (de) Texte für Fenster: Menüs, Statuszeile, Meldungsprotokoll, Hinweise, Überlagerungen, Updateprüfung, Rückgängig und Wiederholen (Fluent).
#
# Jede Id in dieser Datei beginnt mit "window-"; Ids sind über alle
# .ftl-Dateien eindeutig (ein Test schlägt bei Wiederholung fehl).
# Textregeln wie in main.ftl.

## Menüs (app.rs): warum ein Eintrag nicht verfügbar ist

window-busy = Zuerst die Anpassung abbrechen (Esc)
# Dasselbe, wo kein Bedienelement das Gewünschte nennt: wofür sie abzubrechen ist.
window-busy-to = { window-busy }, um { $purpose ->
        [open] eine Datei zu öffnen
        [airfoil] ein anderes Profil anzuzeigen
        [run] einen anderen Lauf anzuzeigen
        [tab] das Projekt zu wechseln
       *[defaults] die Standardeinstellungen wiederherzustellen
    }
window-at-defaults = Diese Felder enthalten bereits die Standardeinstellungen
window-restore-defaults-tip = Alle Anpassungseinstellungen auf ihre Standardwerte setzen (Strg+Z macht das rückgängig)
window-no-project = Noch kein Projekt: zuerst ein Profil öffnen (Strg+O)
window-no-fit = Zuerst einen Spline anpassen (Strg+Eingabe)
window-no-files = Erfordert Chrome oder Edge, die Ordner und Dateien direkt öffnen können
window-select-runs-first = Zuerst Läufe im Laufprotokoll auswählen
window-no-runs-yet = Noch keine Läufe: zuerst ein Profil anpassen
window-selected-no-runs = Die ausgewählten Profile haben noch keinen Lauf
window-browser-closes-page = Der Browser schließt die Seite
window-nothing-to-undo = Nichts rückgängig zu machen
window-nothing-to-redo = Nichts zu wiederholen
window-no-deleted-runs = Keine gelöschten Läufe zum Wiederherstellen
window-no-airfoil-on-screen = Kein Profil angezeigt
window-open-airfoil-to-fit = Ein Profil öffnen, um es anzupassen (Strg+O)
window-no-fit-running = Es läuft keine Anpassung
window-no-filter-set = Kein Filter gesetzt
window-run-column-always = Diese Spalte wird immer angezeigt

## Menüs (app.rs): Einträge

# Bearbeiten > Rückgängig und Wiederholen mit dem Schritt, den sie
# zurücknehmen ($step: „Kontrollpunkte von 25 auf 30“).
window-undo = &Rückgängig
window-undo-step = &Rückgängig: { $step }
window-redo = &Wiederholen
window-redo-step = &Wiederholen: { $step }
# Was die Statuszeile sagt, sobald sie ihn genommen haben.
window-undone = Rückgängig gemacht
window-undone-step = Rückgängig gemacht: { $step }
window-redone = Wiederholt
window-redone-step = Wiederholt: { $step }
# Bearbeiten > Gelöschte Läufe wiederherstellen, ohne Löschung zu nennen (runlog.ftl nennt eine).
window-restore-deleted = &Gelöschte Läufe wiederherstellen
# Anpassen > Live-Vorschau.
window-live-minimal = &Minimal
window-live-moderate = M&ittel
window-live-detailed = &Detailliert
# Datei > Zuletzt geöffnet.
window-clear-recent = Liste &leeren
window-no-recent-files = Keine zuletzt geöffneten Dateien

## Rechtes Ende der Menüleiste: Version und Update

window-version-tip = { $name }. Klicken, um nach einer neueren Version zu suchen.
window-version-tip-newer = { $name }. { $version } ist verfügbar. Klicken, um erneut zu suchen.
# Die Fensterknöpfe in der Titelleiste (Windows).
window-minimize = Minimieren
window-maximize = Maximieren
window-restore = Wiederherstellen
window-close = Schließen
# Die Registerkarten der geöffneten Projekte: das Kreuz einer, die Liste aller.
window-close-project = { $name } schließen
window-open-projects = Geöffnete Projekte
window-update-button = Auf { $version } aktualisieren
window-update-tip = { $app } { $version } ist verfügbar: Änderungen ansehen und die neue Version herunterladen.

## Statuszeile (app.rs)

window-adjusted = { $field }: { $note }
window-restored-defaults = Standardeinstellungen wiederhergestellt

## Ablegen über dem Fenster (app.rs)

window-drop-file = Ablegen, um die Datei zu öffnen
window-drop-unnamed = Ablegen, um { $count ->
        [one] { $count } Datei
       *[other] { $count } Dateien
    } zu öffnen: jedes Projekt in einem eigenen Tab, sonst jedes Profil (.dat)
window-drop-name = Ablegen, um { $name } zu öffnen
# $others: Mit den Projekten werden andere Dateien abgelegt, die nicht geöffnet werden.
window-drop-projects = Ablegen, um { $count ->
        [one] { $count } Projekt
       *[other] { $count } Projekte
    } { $others ->
        [yes] zu öffnen, nicht die anderen Dateien
       *[no] zu öffnen
    }
window-drop-airfoils = Ablegen, um { $count ->
        [one] { $count } Profil
       *[other] { $count } Profile
    } zu öffnen
window-drop-folder = Ablegen, um die Profile in { $name } zu öffnen
window-drop-mixed = Ablegen, um die Profile aus { $count ->
        [one] { $count } Datei und Ordner
       *[other] { $count } Dateien und Ordnern
    } zu öffnen

## Einstellungsspalte (sidebar.rs)

window-open-tip = Profildatei oder Projekt öffnen (Strg+O)
window-needs-varpro = Eine Toleranzsuche erfordert VarPro LM („Optimierer“)
window-sweep-to = bis
window-sweep-end-name = { $name }, Endwert
window-range = { $from } bis { $to }
window-load-holds-run = Die Felder enthalten die Einstellungen von Lauf { $run }
window-load-holds-search = Die Felder enthalten die Einstellungen von Suche { $search }
window-load-run = Die Einstellungen des im Laufprotokoll ausgewählten Laufs { $run } in die Felder laden (Eingabe im Laufprotokoll)
window-load-search = Die Einstellungen der im Laufprotokoll ausgewählten Suche { $search } in die Felder laden (Eingabe im Laufprotokoll)
window-hide-sidebar = Seitenleiste ausblenden (Strg+B)
window-show-sidebar = Seitenleiste einblenden (Strg+B)
window-no-airfoil-loaded = Kein Profil geladen
window-no-airfoil-hint = Eine .dat-Datei oder ein Projekt öffnen (Strg+O)
window-airfoil-detail = { $points ->
        [one] { $points } Punkt
       *[other] { $points } Punkte
    }, { $decimals ->
        [one] { $decimals } Nachkommastelle
       *[other] { $decimals } Nachkommastellen
    }
window-from-airfoil = Aus dem Profil
window-tol-decimals = Eine Einheit der letzten Nachkommastelle der Datei
window-tol-noise = Aus dem Rauschen der Punkte bestimmt
window-tol-size = Ein Millionstel der Profiltiefe
window-cancelled = Abgebrochen
window-knot-gap-tip =
    Kleinster Abstand der freien Knoten, als Anteil eines Abschnitts.
    Mit engeren Knoten folgt die Kurve den Daten genauer, kann sich aber zwischen den Punkten stark krümmen, und Anpassungen dauern länger.

window-continuity-g0 = G0: Die Abschnitte schließen lückenlos aneinander an, eine scharfe Ecke ist möglich
window-continuity-c0 = C0: Die Abschnitte schließen lückenlos aneinander an, eine scharfe Ecke ist möglich
window-continuity-g1 = G1: Die Tangentenrichtung stimmt am Übergang überein (übliche G1-Stetigkeit im CAD; geht beim Mischen verloren)
window-continuity-g2 = G2: Die Krümmung stimmt am Übergang überein (übliche G2-Stetigkeit im CAD; geht beim Mischen verloren)
window-continuity-g3 = G3: Die Änderung der Krümmung stimmt am Übergang überein (übliche G3-Stetigkeit im CAD; geht beim Mischen verloren)
window-continuity-c1 = C1: Die erste Ableitung stimmt am Übergang überein (strenger als G1, erfordert mehr Kontrollpunkte; bleibt beim Mischen erhalten)
window-continuity-c2 = C2: Die ersten zwei Ableitungen stimmen am Übergang überein (strenger als G2, erfordert mehr Kontrollpunkte; bleibt beim Mischen erhalten)
window-continuity-c3 = C3: Die ersten drei Ableitungen stimmen am Übergang überein (strenger als G3, erfordert mehr Kontrollpunkte; bleibt beim Mischen erhalten)

# Wo die Punkte eine Ecke haben: $places zählt die Orte auf, jeder mit
# seiner Präposition; $count ist ihre Anzahl.
window-place-x = bei x { $x }
window-corner-at = { $count ->
        [one] Ecke { $places }
       *[other] Ecken { $places }
    }
window-corner-at-tip = Ein Übergang liegt auf einem Punkt, an dem die Punktfolge scharf abknickt, weit stärker als an den Nachbarpunkten.
window-corner-sparse = Unklar, dünn verteilte Punkte
window-corner-sparse-tip = Die Punktfolge knickt an einem Übergang scharf ab, die Punkte liegen dort aber mehr als 1 % der Profiltiefe auseinander, und die Seiten treffen sich nicht in einem Punkt: Es sind zu wenige, um eine Ecke von einer engen Rundung zu unterscheiden. Nicht mit G0 verbunden.
window-corner-none = Kein Übergang auf einer Ecke
window-corner-none-tip = { $count ->
        [one] Die Punktfolge hat eine Ecke { $places }, an der die Einstellung „Abschnitte“ keinen Übergang vorsieht: Die Kurve wird dort wie der Rest ihrer Seite angepasst.
       *[other] Die Punktfolge hat Ecken { $places }, an denen die Einstellung „Abschnitte“ keinen Übergang vorsieht: Die Kurve wird dort jeweils wie der Rest ihrer Seite angepasst.
    }

# Wo ein Übergang liegt, mit seiner Präposition (x/c entlang der Sehne).
window-place-nose = an der Nase
window-place-nose-short = Nase
window-place-upper = bei x { $x }, Oberseite
window-place-lower = bei x { $x }, Unterseite

# Die Einstellungen, wie Statuszeile, Markierungen und Rückgängig sie nennen.
window-field-goal = Ziel
window-field-target = Kriterium
window-field-max-deviation = maximale Abweichung
window-field-rms-deviation = RMS-Abweichung
window-field-degree = Grad
window-field-start-count = Startanzahl
window-field-control-points = Kontrollpunkte
window-field-bezier = Bézier
window-field-sections = Abschnitte
window-field-continuity = Stetigkeit
window-field-per-junction = Stetigkeit je Übergang
window-field-corners = Ecken
window-field-optimizer = Optimierer
window-field-knots = Knoten
window-field-parameterization = Parametrisierung
window-field-knot-spacing = Knotenabstand
window-field-smoothing = Glättung
window-field-junctions = Positionen der Übergänge
window-used-single-spans = einsegmentig
window-used-several-spans = mehrsegmentig
window-used-corners-g0 = G0 an Ecken
window-used-corners-none = kein G0 an Ecken
window-used-optimized-positions = optimierte Positionen
window-used-fixed-positions = feste Positionen
window-step-change = { $name } von { $from } auf { $to }
window-step-settings = { $count ->
        [one] { $count } Einstellung
       *[other] { $count } Einstellungen
    }

window-ref-run = Lauf { $run }
window-ref-search = Suche { $search }
window-state-same = Wie { $reference }
window-state-differs = Unterschiede zu { $reference }: { $fields }
window-state-more = { $fields } und { $count } weitere
window-state-fitting = Anpassung mit diesen Einstellungen läuft. Esc bricht ab.
window-state-no-run = Kein Lauf angezeigt
# Eine gespeicherte Mischung, aus keiner Anpassung: die Statuszeile, und warum „Einstellungen laden“ für sie nicht geht.
window-state-mix = Lauf { $run } ist eine Mischung und hat keine Anpassungseinstellungen
window-tick-run = Lauf { $run } verwendete { $value }
window-tick-search = Suche { $search } verwendete { $value }

window-head-tolerance = Toleranz { $tolerance }
window-head-tolerance-max = Toleranz { $tolerance }, maximale Abweichung
window-head-tolerance-rms = Toleranz { $tolerance }, RMS-Abweichung
window-head-degree = Grad { $degree }
window-head-count = { $count } Kontrollpunkte
window-head-count-from = ab { $count } Kontrollpunkten
window-head-from = ab { $count }
window-head-sections = { $sections } Abschnitte
window-head-one-section = 1 Abschnitt
window-head-varpro-uniform = VarPro LM, gleichmäßige Knoten, Glättung { $smoothing }
window-head-varpro-free = VarPro LM, freie Knoten, Abstand { $spacing }, Glättung { $smoothing }
window-head-varpro-uniform-short = VarPro LM, gleichmäßig, Glättung { $smoothing }
window-head-varpro-free-short = VarPro LM, frei, Abstand { $spacing }, Glättung { $smoothing }
window-head-lsq-centripetal = Direct LSQ, zentripetal
window-head-lsq-arc-length = Direct LSQ, Bogenlänge

## Anpassungsbereich (sidebar.rs): Planzeile und laufende Schaltfläche

window-fit-more = Alle Profile oder die ausgewählten anpassen
window-progress-evaluations = { $count ->
        [one] { $count } Auswertung
       *[other] { $count } Auswertungen
    }
window-progress-search = Suche läuft, Anpassung { $fit }
window-progress-steps = Anpassung { $fit } von { $of }
window-plan-starting = Die Anpassung startet.
window-plan-tolerance-max = Toleranzsuche: von { $start } Kontrollpunkten zu einer Anzahl, bei der jeder Punkt innerhalb der Toleranz { $tolerance } bleibt; mit einem Kontrollpunkt weniger wird sie verfehlt.
window-plan-tolerance-rms = Toleranzsuche: von { $start } Kontrollpunkten zu einer Anzahl, bei der die RMS-Abweichung innerhalb der Toleranz { $tolerance } bleibt; mit einem Kontrollpunkt weniger wird sie verfehlt.
window-plan-fit = Anpassung mit { $count } Kontrollpunkten, Grad { $degree }.
window-plan-fit-joined = Anpassung mit { $count } Kontrollpunkten, Grad { $degree }, { $continuity }.
window-sweep-from-count = ab { $count } Kontrollpunkten
window-sweep-count-range = Kontrollpunkte { $range }
window-sweep-count-per-section = { $count } Kontrollpunkte je Abschnitt
window-sweep-degree = Grad { $degree }
window-sweep-sections-range = Abschnitte { $range }
window-sweep-smoothing = Glättung { $range }
window-sweep-within-max = jeder Punkt innerhalb von { $tolerance }
window-sweep-within-rms = RMS-Abweichung innerhalb von { $tolerance }
window-sweep-fits = { $count ->
        [one] { $count } Anpassung
       *[other] { $count } Anpassungen
    }: { $parts }.
window-sweep-searches = { $count ->
        [one] { $count } Toleranzsuche
       *[other] { $count } Toleranzsuchen
    }: { $parts }.
window-sweep-left-out = { $count ->
        [one] 1 Kombination entfällt: zu wenige Kontrollpunkte für ihren Grad und ihre Übergänge oder ein zu niedriger Grad für ihre Stetigkeit.
       *[other] { $count } Kombinationen entfallen: zu wenige Kontrollpunkte für ihren Grad und ihre Übergänge oder ein zu niedriger Grad für ihre Stetigkeit.
    }
window-fit-words = { $count } Kontrollpunkte, Grad { $degree }
window-fit-words-joined = { $count } Kontrollpunkte, Grad { $degree }, { $continuity }
window-doing-fit = Anpassung läuft: { $what }.
window-doing-search = Toleranzsuche: Anpassung { $fit }, ab { $counts } Kontrollpunkten.
window-doing-search-last-max = Toleranzsuche: Anpassung { $fit }; die letzte mit { $counts } Kontrollpunkten erreichte eine maximale Abweichung von { $error }.
window-doing-search-last-rms = Toleranzsuche: Anpassung { $fit }; die letzte mit { $counts } Kontrollpunkten erreichte eine RMS-Abweichung von { $error }.
window-doing-sweep = Anpassung { $n } von { $of } läuft.
window-doing-sweep-step = Anpassung { $n } von { $of } läuft: { $step }.
window-doing-lowest = Bisher kleinste RMS-Abweichung { $rms }.
window-doing-airfoil = { $name } wird angepasst.
window-doing-airfoil-step = { $name } wird angepasst: { $step }.
window-doing-airfoils = { $name } wird angepasst, Profil { $n } von { $of }.
window-doing-airfoils-step = { $name } wird angepasst, Profil { $n } von { $of }: { $step }.

## Übergangskette (chain.rs)

window-junction-number = Übergang { $number }
window-junction-at = Übergang { $place }
window-junction-set-own = { $spec }, unabhängig von „Stetigkeit“
window-junction-set-continuity = { $spec }, wie „Stetigkeit“
window-junction-tip = { $title }: { $set }
window-junction-tip-corner =
    { $title }: { $corner }, auf einer Ecke der Daten („Ecken“).
    Ohne „Ecken“: { $set }
window-chain-more = +{ $count ->
        [one] { $count } weiterer
       *[other] { $count } weitere
    }
window-chain-more-name = Weitere Übergänge
window-chain-more-tip = Die übrigen Übergänge
window-same-as-continuity = Wie „Stetigkeit“ ({ $continuity })

## Blatt (sheet.rs)

window-invitation = Mit einem Profil beginnen
window-start-open = Profil oder Projekt öffnen
window-start-naca = Neues NACA-Profil
window-start-drop = Oder .dat-Dateien, einen Ordner oder eine .splineairfoil-Datei hier ablegen.
window-recent-files = Zuletzt geöffnete Dateien
window-hide-trace = Verlauf ausblenden
window-show-trace = Verlauf einblenden
window-show-report-column = Berichtsspalte einblenden
window-stop-comparing = Vergleich beenden (Esc)
window-export = Exportieren
window-no-airfoil = Kein Profil
window-run-fitting = wird angepasst
window-run-of-search = Lauf { $run } der Suche { $search }
window-not-fitted-yet = noch nicht angepasst
# Das angezeigte Profil hat Läufe, aber keiner wird angezeigt.
window-no-run-shown = kein Lauf angezeigt
window-chip-corner = { $label }, Ecke
# $mix: yes bei einer Mischung, die nicht angepasst wurde.
window-junction-fitted =
    { $mix ->
        [yes] Übergang { $at }, { $label }-stetig
       *[no] Übergang { $at }, { $label }-stetig angepasst
    }
# Die Leerzeichen in einer Größe und vor ihrer Zahl sind geschützt.
window-junction-fitted-measured =
    { $mix ->
        [yes] Übergang { $at }, { $label }-stetig: Spalt { $gap }, Winkel { $angle }, Δκ { $dk }, Δ dκ/ds { $ddk }
       *[no] Übergang { $at }, { $label }-stetig angepasst: Spalt { $gap }, Winkel { $angle }, Δκ { $dk }, Δ dκ/ds { $ddk }
    }
window-callout = Maximale Abweichung { $deviation }
window-callout-times = Maximale Abweichung { $deviation }, das { $times }-Fache der Toleranz
window-worst-no-airfoil = Es gibt keinen ungünstigsten Punkt: ein Profil öffnen (Strg+O) und anpassen
window-worst-fitting = Der ungünstigste Punkt erscheint, sobald die Anpassung fertig ist
window-worst-failed = Die Anpassung ist fehlgeschlagen, daher gibt es keinen ungünstigsten Punkt
window-worst-unfitted = Es gibt keinen ungünstigsten Punkt, auf den gezoomt werden könnte: zuerst das Profil anpassen
window-worst-no-run = Es gibt keinen ungünstigsten Punkt, auf den gezoomt werden könnte: einen Lauf auswählen oder das Profil anpassen
window-worst-mix = Eine Mischung wird nicht an Punkte angepasst und hat daher keinen ungünstigsten Punkt

## Bedienelemente (widgets.rs)

window-temperature = Farbtemperatur
window-copy = Kopieren
window-copied = Kopiert
window-sweep-tip = Wertebereich variieren: eine Anpassung je Wert oder je Kombination mit den anderen variierten Einstellungen
window-number-unreadable = Eine Zahl eingeben, etwa 1000, 1e-5 oder { $half }
window-whole-number-unreadable = Eine ganze Zahl eingeben, etwa 1000
window-number-thousands-or-ones = Tausend oder eins? { $thousands } oder { $ones } schreiben
window-cancel = Abbrechen
window-cancelling = Wird abgebrochen...
window-remove-token = { $token } entfernen
window-remove-filter = Diesen Filter entfernen
window-search-columns = Spalten durchsuchen
window-no-column = Keine Spalte passt

## Tastenkürzel (keys.rs): Tasten in Worten

window-key-redo = Strg+Y oder Strg+Umschalt+Z
window-key-open-menu = Alt und der unterstrichene Buchstabe
window-key-shift-move = Umschalt mit einer Bewegungstaste
window-key-ctrl-move = Strg mit einer Bewegungstaste
window-key-box-select = Umschalt+Ziehen, Strg+Umschalt+Ziehen
window-key-filter = Strg+F oder /
window-key-filter-pop = Rücktaste im leeren Filterfeld
window-key-filter-remove = Rücktaste oder Entf
window-key-filter-keep = Eingabe im Filterfeld
window-key-filter-clear = Esc im Filterfeld
window-key-col-sort = Eingabe oder Leertaste
window-key-col-keep = Eingabe im Bedingungsfeld
window-key-col-add = Umschalt+Eingabe im Bedingungsfeld
window-key-presets = 0 bis 3
window-key-recent = 1 bis 5

# Die Schrittpfeile eines Zahlenfelds, für Bildschirmleser.
window-step-up = Erhöhen
window-step-down = Verringern
# Das Kreuz rechts in einem Textfeld, für Bildschirmleser.
window-clear-field = Leeren
