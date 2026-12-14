# SplineAirfoilDesigner — Deutsch (de) UI-Texte & Tooltips (Fluent)
#
# Regeln (Logbook-Gestaltung, deutsches Glossar):
# - Satzanfang und Substantive groß, sonst klein; Befehle im Infinitiv ("Projekt speichern")
# - Ausgeschrieben, keine Abkürzungen (kein "z. B.", "bzw.", "max."); keine Doppelpunkte am Ende
# - Keine Emoji, Aufzählungspunkte oder Mittelpunkte; deutsche Anführungszeichen „…“
# - Tastennamen deutsch: Strg, Umschalt, Eingabe, Entf, Pfeil links/rechts/auf/ab
# - Menü-Kürzel (&) innerhalb jedes Menüs eindeutig

## Menüs & obere Leiste

menu-file = &Datei
menu-edit = &Bearbeiten
menu-fit = &Anpassen
menu-runs = &Läufe
menu-view = A&nsicht
menu-help = &Hilfe

menu-new-naca = &Neues NACA-Profil...
menu-open-airfoil = Profil &öffnen...
menu-open-folder = &Ordner mit Profilen öffnen...
menu-open-recent = &Zuletzt geöffnet
menu-clear-recent = Liste &leeren
menu-save-airfoil = Angepasstes Profil speichern (.dat)...
menu-save-spline = Spline speichern (.spline.dat)...
menu-save-splines = Splines der ausgewählten Läufe speichern...
menu-export-cad = CAD exportieren (STEP, IGES, DXF)...
menu-new-project = Neues &Projekt
menu-open-project = Pro&jekt öffnen...
menu-save-project = Projekt &speichern
menu-save-project-as = Projekt speichern &unter...
menu-export-parquet = Läufe als Parquet exportieren...
menu-exit = &Beenden

menu-copy-runs = Ausgewählte Läufe &kopieren
menu-delete-runs = Ausgewählte Läufe &löschen
menu-restore-runs = &Gelöschte Läufe wiederherstellen
menu-paste-airfoil = Profil &einfügen
menu-remove-airfoil = Profil aus Projekt ent&fernen

menu-fit-spline = &Spline anpassen
menu-cancel-fit = Ab&brechen
menu-load-settings = Einstellungen &laden
menu-restore-defaults = Standardeinstellungen &wiederherstellen
menu-live-preview = Live-&Vorschau
menu-live-minimal = &Minimal
menu-live-moderate = M&ittel
menu-live-detailed = &Detailliert

menu-filter-runs = Läufe &filtern
menu-clear-filters = Alle Filter &entfernen
menu-invert-filter = Filter &umkehren
menu-next-attention = &Nächster auffälliger Lauf
menu-prev-attention = &Vorheriger auffälliger Lauf
menu-rows = &Zeilen
menu-columns = &Spalten
menu-chart = &Diagramm
menu-only-differences = Nur Unte&rschiede
menu-shown-columns = &Angezeigte Spalten
menu-reset-column-order = Ursprüngliche Spalten&reihenfolge wiederherstellen

menu-fit-report = &Anpassungsbericht
menu-sidebar = &Seitenleiste
menu-explorer = Projekt-&Explorer
menu-trace = &Verlauf
menu-report-column = &Berichtsspalte
menu-theme = &Farbschema...
menu-motion = Scrollen und &Zoomen...
menu-preferences = &Optionen...
menu-trace-deviation = &Abweichung
menu-trace-curvature = &Krümmung

menu-shortcuts = &Tastenkürzel
menu-about = &Über
menu-check-updates = Nach &Updates suchen
menu-check-on-start = Beim &Programmstart prüfen

menu-open-airfoil-tip = Profildatei oder Projekt öffnen (Strg+O)
menu-select-runs-first = Zuerst Läufe im Laufprotokoll auswählen
menu-project-empty = Das Projekt ist bereits leer
menu-no-runs-yet = Zuerst ein Profil anpassen
menu-browser-closes-page = Zum Beenden den Browser-Tab schließen
menu-nothing-to-undo = Nichts rückgängig zu machen
menu-nothing-to-redo = Nichts zu wiederholen
menu-no-deleted-runs = Keine gelöschten Läufe zum Wiederherstellen
menu-no-airfoil = Kein Profil geladen
menu-open-airfoil-to-fit = Ein Profil zum Anpassen öffnen (Strg+O)
menu-no-fit-running = Es läuft keine Anpassung
menu-no-filter-set = Kein Filter aktiv
menu-columns-only-differences = Nur in der Spaltenansicht verfügbar (P)
menu-run-column-always-shown = Die Spalte „Lauf“ ist immer sichtbar
menu-window-too-narrow-report = Das Fenster ist zu schmal für die Seitenspalte; stattdessen die Registerkarte „Bericht“ verwenden
menu-no-recent-files = Keine zuletzt geöffneten Dateien
menu-recent-files-hint = Zuletzt geöffnete Dateien erscheinen hier
menu-cancel-fit-first = Zuerst die laufende Anpassung abbrechen (Esc)
menu-settings-already-default = Die Anpassungseinstellungen stehen bereits auf Standard
menu-restore-defaults-tip = Alle Anpassungseinstellungen auf Standard zurücksetzen (Strg+Z macht es rückgängig)
menu-no-project-yet = Zuerst ein Profil öffnen, um ein Projekt zu beginnen (Strg+O)
menu-fit-spline-first = Zuerst einen Spline anpassen (Strg+Eingabe)
menu-needs-chrome-or-edge = Der direkte Zugriff auf Ordner und Dateien erfordert Chrome oder Edge
menu-update-check-again = { $name }. Version { $version } ist verfügbar. Zum erneuten Prüfen klicken.
menu-update-check-tip = { $name }. Klicken, um nach einer neueren Version zu suchen.
menu-update-available-tip = { $name } { $version } ist verfügbar. Klicken, um die Versionshinweise zu lesen und die Version herunterzuladen.

## UI-Beschriftungen — Seitenleiste & Auswahlfelder

label-fit-settings = Anpassungseinstellungen
label-airfoil = Profil
label-goal = Ziel
label-target = Kriterium
# Ein Wort statt „Maximale Abweichung“: Der Text ist Beschriftung und Zelle
# der Auswahl „Kriterium“ zugleich und bestimmt die Breite der Seitenleiste;
# „Maximale Abweichung“ ergäbe 454 Punkt, mehr als die erlaubten 420.
label-max-deviation = Maximalabweichung
label-rms-deviation = RMS-Abweichung
label-degree = Grad
label-control-points = Kontrollpunkte
label-start-count = Startanzahl
label-step = Schrittweite
label-bezier = Bézier
label-single-span = Einsegmentig
label-sections = Abschnitte
label-continuity = Stetigkeit
label-per-junction = Je Übergang
label-corners = Ecken
label-join-g0 = Mit G0 verbinden
label-optimizer = Optimierer
label-knots = Knoten
label-parameterization = Parametrisierung
label-knot-spacing = Knotenabstand
label-smoothing = Glättung
label-junctions = Übergänge
label-optimize-positions = Positionen optimieren
label-live-preview = Live-Vorschau
label-curve = Kurve
label-solver = Löser
label-auto = Automatisch
label-fit-spline = Spline anpassen

choice-fixed-count = Feste Anzahl
choice-tolerance = Toleranz
choice-uniform = Gleichmäßig
choice-free = Frei
choice-centripetal = Zentripetal
choice-arc-length = Bogenlänge
choice-minimal = Minimal
choice-moderate = Mittel
choice-detailed = Detailliert

## UI-Beschriftungen — Bereiche, Registerkarten & Optionen

tab-profile = Profil
tab-trace = Verlauf
tab-report = Bericht
tab-points = Punkte
tab-data = Daten
tab-control-points = Kontrollpunkte
tab-rows = Zeilen
tab-columns = Spalten
tab-chart = Diagramm

toggle-curve = Kurve
toggle-polygon = Kontrollpolygon
toggle-knots = Knoten
toggle-comb = Krümmungskamm
toggle-points = Krümmungspunkte
toggle-deviation = Abweichung

prefs-title = Optionen
prefs-appearance = Erscheinungsbild
prefs-mode = Modus
prefs-mode-system = System
prefs-mode-light = Hell
prefs-mode-dark = Dunkel
prefs-temperature = Farbtemperatur
prefs-cool = Kühl
prefs-warm = Warm
prefs-neutral = Neutral
prefs-language = Sprache
prefs-language-system = System
prefs-language-system-tip = Der Sprache des Betriebssystems folgen
prefs-motion = Animation
prefs-scrolling = Scrollen
prefs-zooming = Zoomen
prefs-default = Standard
prefs-runs = Läufe
prefs-profiles = Profilskizzen
prefs-profiles-show = Kontur jedes Profils im Laufprotokoll anzeigen
prefs-close = Schließen
prefs-off = Aus
prefs-ms-suffix =  Millisekunden

## Seitenleiste — Anpassungseinstellungen

sidebar-open-tip = Profildatei oder Projekt öffnen (Strg+O)
sidebar-tolerance-needs-varpro = Die Toleranzsuche erfordert VarPro LM („Löser“)
sidebar-tolerance-only = Nur verfügbar, wenn „Ziel“ auf „Toleranz“ steht
sidebar-sweep-end-tip = Endwert der Parametervariation
sidebar-sweep-step-tip = Schrittweite zwischen den variierten Werten
sidebar-restore-defaults = Standardeinstellungen wiederherstellen
sidebar-load-settings = Einstellungen laden
sidebar-hide = Seitenleiste ausblenden (Strg+B)
sidebar-show = Seitenleiste einblenden (Strg+B)
sidebar-no-airfoil = Kein Profil geladen
sidebar-no-airfoil-hint = Eine .dat-Datei oder ein Projekt öffnen (Strg+O)
sidebar-fit-running = Anpassung mit diesen Einstellungen läuft. Esc bricht ab.
sidebar-no-run-shown = Kein Lauf angezeigt
sidebar-same-as-run = Einstellungen stimmen mit Lauf { $run } überein
sidebar-same-as-search = Einstellungen stimmen mit Suche { $search } überein
sidebar-load-run-tip = Einstellungen von Lauf { $run } in diese Felder laden (Eingabe im Laufprotokoll)
sidebar-load-search-tip = Einstellungen von Suche { $search } in diese Felder laden (Eingabe im Laufprotokoll)
sidebar-load-select-one = Einen einzelnen Lauf im Laufprotokoll auswählen, um seine Einstellungen zu laden

sidebar-goal-fixed-tip = Mit der angegebenen Anzahl Kontrollpunkte je Abschnitt anpassen
sidebar-goal-tolerance-tip = Die kleinste Anzahl Kontrollpunkte suchen, mit der das Profil innerhalb der Zieltoleranz bleibt
sidebar-target-max-tip = Den Abstand jedes Datenpunkts zur Kurve innerhalb der Toleranz halten
sidebar-target-rms-tip = Den quadratischen Mittelwert (RMS) der Abstände aller Datenpunkte innerhalb der Toleranz halten (einzelne Punkte dürfen sie überschreiten)
sidebar-tol-max-tip = Größter zulässiger orthogonaler Abstand eines Datenpunkts zur Kurve, bezogen auf die Profiltiefe
sidebar-tol-rms-tip = Zielwert für den quadratischen Mittelwert der orthogonalen Abstände der Datenpunkte zur Kurve, bezogen auf die Profiltiefe
sidebar-tol-auto-derived-tip = Aus den Profildaten abgeleitet; „Automatisch“ deaktivieren, um eine eigene Toleranz einzugeben
sidebar-tol-auto-tip = Toleranz aus der Anzahl der Nachkommastellen der Datei und dem geschätzten Punktrauschen ableiten
sidebar-tol-note-decimal = Eine Einheit der letzten Nachkommastelle der Datei
sidebar-tol-note-noise = Aus dem Rauschen der Datenpunkte geschätzt
sidebar-tol-note-millionth = Ein Millionstel der Profiltiefe

sidebar-bezier-degree-locked = Im Bézier-Modus passt die Toleranzsuche den Grad gemeinsam mit den Kontrollpunkten an
sidebar-degree-tip = Polynomgrad jedes B-Spline-Abschnitts (üblich sind 3, 4 oder 5)
sidebar-count-locked = Wird während der Toleranzsuche automatisch gewählt
sidebar-count-tip = Kontrollpunkte je Abschnitt. Mehr Punkte erlauben eine genauere Anpassung, verlängern aber die Optimierung.
sidebar-bezier-tip =
    Ein: Jeder Abschnitt ist eine einsegmentige Bézier-Kurve (Kontrollpunkte = Grad + 1); die Toleranzsuche passt Grad und Anzahl gemeinsam an.
    Aus: Grad und Kontrollpunkte sind unabhängig voneinander, was mehrsegmentige B-Splines erlaubt.
sidebar-sections-tip = Anzahl der aneinandergereihten Spline-Abschnitte. Zwei Abschnitte (Standard) teilen Ober- und Unterseite an der Vorderkante.
sidebar-one-section-no-junctions = Ein einzelner Abschnitt hat keine Übergänge
sidebar-direct-lsq-parametric = Direct LSQ verwendet stets parametrische Stetigkeit (C)
sidebar-per-junction-tip = Stetigkeit einzelner Übergänge überschreiben; zum Ändern ein Übergangsfeld anklicken
sidebar-corners-tip =
    Erlaubt eine G0-Ecke (oder C0-Ecke) an jedem Übergang, der auf einer scharfen Ecke der Daten liegt, und verhindert so Krümmungsspitzen an einer scharfen Nase.
    Aus: Die Einstellung „Stetigkeit“ gilt für jeden Übergang.
sidebar-corner-detected = Ein Übergang liegt auf einer scharfen Ecke der Daten.
sidebar-corner-sparse-title = Unklar, Punkte zu dünn verteilt
sidebar-corner-sparse-tip = Die Punkte knicken nahe einem Übergang stark ab, liegen aber mehr als 1 % der Profiltiefe auseinander, und die beiden Seiten treffen sich nicht in einem Eckpunkt; daher wird keine G0-Ecke eingefügt.
sidebar-corner-no-junction-title = Ecke außerhalb der Übergänge
sidebar-corner-no-junction-tip = Bei { $where } wurde eine scharfe Ecke erkannt, an der die Einstellung „Abschnitte“ keinen Übergang setzt; sie wird glatt angepasst.

# Ganze Sätze je Ordnung: Die deutschen Meldungen wählen nach $order und
# verwenden die Bausteine $what und $derivatives nicht. Die Bausteine
# bleiben definiert, weil der Code sie weiterhin nachschlägt.
sidebar-continuity-g0 = { $letter }0: Die Abschnitte schließen lückenlos aneinander an, eine scharfe Ecke ist erlaubt
sidebar-continuity-g =
    { $order ->
        [1] G1: Die Tangentenrichtung stimmt am Übergang überein (übliche G1-Stetigkeit im CAD)
        [2] G2: Die Krümmung stimmt am Übergang überein (übliche G2-Stetigkeit im CAD)
       *[3] G3: Die Änderung der Krümmung stimmt am Übergang überein (übliche G3-Stetigkeit im CAD)
    }
sidebar-continuity-c =
    { $order ->
        [1] C1: Die erste Ableitung stimmt bezüglich des Datenparameters am Übergang überein (strenger als G1, erfordert mehr Kontrollpunkte)
        [2] C2: Die ersten zwei Ableitungen stimmen bezüglich des Datenparameters am Übergang überein (strenger als G2, erfordert mehr Kontrollpunkte)
       *[3] C3: Die ersten drei Ableitungen stimmen bezüglich des Datenparameters am Übergang überein (strenger als G3, erfordert mehr Kontrollpunkte)
    }
sidebar-continuity-tangent = Tangentenrichtung
sidebar-continuity-curvature = Krümmung
sidebar-continuity-curvature-rate = Änderung der Krümmung
sidebar-continuity-deriv-1 = die erste Ableitung
sidebar-continuity-deriv-2 = die ersten zwei Ableitungen
sidebar-continuity-deriv-3 = die ersten drei Ableitungen

sidebar-knots-uniform-tip = Knoten im Kurvenparameter gleichmäßig verteilen
sidebar-knots-free-tip = Knotenpositionen optimieren, um die Abweichung zu verringern
sidebar-knots-spacing-locked = Nur bei freien Knoten verfügbar; gleichmäßige Knoten haben gleiche Abstände
sidebar-knots-spacing-tip = Kleinster Abstand zwischen freien Knoten als Bruchteil eines Abschnitts. Kleinere Abstände folgen engen Details genauer, können aber Schwingungen erzeugen und die Anpassung verlangsamen.
sidebar-smoothing-tip = Gewichtung der Biegeenergie für VarPro LM (0 schaltet die Glättung ab; Standard { $default })
sidebar-param-centripetal-tip = Startparameter nach der Quadratwurzel der Punktabstände verteilen; folgt stark gekrümmten Nasen genauer
sidebar-param-arc-tip = Startparameter proportional zur Bogenlänge entlang der Datenpunkte verteilen
sidebar-optimize-junctions-tip = Übergangspunkte frei verschieben lassen, sodass sie den gemeinsamen Datenpunkt bestmöglich annähern, statt sie auf diesem Datenpunkt festzuhalten

sidebar-live-minimal-tip = Diagramme erst nach Abschluss der Anpassung aktualisieren
sidebar-live-moderate-tip = Diagramme während der Anpassung einmal pro Sekunde aktualisieren
sidebar-live-detailed-tip = Diagramme während der Anpassung bei jeder Iteration aktualisieren (langsamer)
sidebar-cancel-sweep-tip = Parametervariation abbrechen (Esc)
sidebar-cancel-airfoils-tip = Anpassung der Profile abbrechen (Esc)
sidebar-cancel-search-tip = Toleranzsuche abbrechen (Esc)
sidebar-cancel-fit-tip = Anpassung abbrechen (Esc)
sidebar-fit-tip = Spline anpassen (Strg+Eingabe)
sidebar-fit-batch-disabled = Zuerst ein Profil öffnen, um mehrere Profile anzupassen (Strg+O)
sidebar-fit-batch-tip = Alle Profile oder die ausgewählten Profile im Projekt anpassen

## Hauptbereich, Profildiagramm & Einblendungen

sheet-start-heading = Mit einem Profil beginnen
sheet-hide-trace = Verlauf ausblenden
sheet-show-trace = Verlauf einblenden
sheet-show-report = Berichtsspalte einblenden
sheet-stop-comparing = Vergleich beenden (Esc)
sheet-export-tip = Angezeigte Anpassung exportieren
sheet-export-disabled-tip = Zum Exportieren zuerst das Profil anpassen
sheet-control-polygon-tip = Kontrollpunkte und Kontrollpolygon jedes Abschnitts anzeigen
sheet-knots-tip = Knotenpositionen entlang jedes Abschnitts markieren
sheet-drop-hint = Oder .dat-Dateien, einen Ordner oder ein .splineairfoil-Projekt hier ablegen.
sheet-no-worst-no-airfoil = Ein Profil öffnen (Strg+O) und anpassen, um den ungünstigsten Punkt zu prüfen
sheet-no-worst-fitting = Der ungünstigste Punkt erscheint, sobald die Anpassung abgeschlossen ist
sheet-no-worst-failed = Die Anpassung ist fehlgeschlagen, daher gibt es keinen ungünstigsten Punkt
sheet-no-worst-unfitted = Zuerst das Profil anpassen, um zum ungünstigsten Punkt zu zoomen

plot-autoscale-tip = Ansicht auf alle Daten zurücksetzen (Doppelklick ins Diagramm)
plot-worst-offscreen-tip = Der ungünstigste Punkt liegt außerhalb der Ansicht. Zum Heranzoomen klicken oder Z drücken.
plot-worst-tip = Zum ungünstigsten Punkt zoomen (Z); erneut Z kehrt zurück

overlay-curve-tip = Angepasste Kurve anzeigen (Pfeil anklicken für die Abtastdichte)
overlay-curve-settings = Einstellungen der Kurve
overlay-curve-density-tip = Anzahl der Auswertungspunkte je Abschnitt. Höhere Werte bleiben auch bei starkem Zoom glatt.
overlay-comb-tip = Krümmungskamm entlang der Kurvennormalen in den Farben der Profilseiten anzeigen (Pfeil anklicken für Messgröße, Maßstab und Dichte)
overlay-comb-settings = Einstellungen des Krümmungskamms
overlay-comb-compressed-tip = Große Krümmungswerte logarithmisch stauchen (wie im Verlauf), damit die Vorderkante sichtbar bleibt
overlay-comb-linear-tip = Jeden Zahn streng proportional zu seinem Wert zeichnen
overlay-comb-auto-tip = Automatisch skalieren, sodass der mittlere Zahn (Median) bei jedem Zoom 8 Punkt lang ist
overlay-comb-fixed-tip = Feste Zahnlänge je Profiltiefe und Werteinheit (über alle Läufe vergleichbar; im gestauchten Modus logarithmisch oberhalb von 1)
overlay-comb-scale-tip = Zahnlänge des Kamms je Profiltiefe und Werteinheit, bezogen auf ein Profil mit Profiltiefe 1
overlay-deviation-tip = Orthogonale Punktabweichungen von der Kurve nach außen überhöht anzeigen; Rot markiert Punkte außerhalb der Toleranz (Pfeil anklicken für den Maßstab)
overlay-deviation-settings = Einstellungen der Abweichung
overlay-deviation-auto-tip = Automatisch skalieren, sodass die Toleranz (oder die größte Abweichung) bei jedem Zoom 14 Punkt lang ist
overlay-deviation-fixed-tip = Abweichungen und Toleranzband mit dem festen Faktor unten überhöhen
overlay-deviation-scale-tip = Überhöhungsfaktor für Abweichungen und Toleranzlinie (1 ist maßstäblich)
overlay-points-tip = Krümmungsextrema (Punkte) und Wendepunkte (Ringe) markieren; Pfeil anklicken für die Datenkrümmung im Verlauf
overlay-points-settings = Einstellungen der Krümmungspunkte
overlay-data-curvature-tip = Diskrete Datenkrümmung aus Kreisen durch je 3 Punkte im Verlauf anzeigen; Rauschen oder Tippfehler erscheinen als Streuung um die angepasste Kurve

## Verlauf

trace-unfitted-hint = Das Profil anpassen, um die Punktabweichungen entlang der Kontur zu messen.
trace-failed-hint = Die Anpassung ist fehlgeschlagen, daher gibt es nichts zu messen.
trace-axis-tip = Stationsachse entlang der Kontur, nahe der Nase gestreckt (je zur Hälfte Bogenlänge und Drehwinkel der Tangente), damit die Krümmung an der Vorderkante lesbar bleibt
trace-data-curvature-toggle = Diskrete Datenkrümmung im Verlauf anzeigen
trace-show-on-profile = Im Profil anzeigen
trace-quantity-tip = Die im Verlauf und im Krümmungskamm angezeigte Ableitung wählen
trace-deviation-tip = Orthogonale Abweichung jedes Datenpunkts entlang der Kontur (oben = außerhalb der Kurve, unten = innerhalb)

## Bericht & Punkte

report-empty-lead = Hier erscheinen die Kennwerte der Anpassung, sobald ein Lauf angezeigt wird: Abweichung, Strakqualität, Stetigkeit und Profilform.
report-empty-action = Das Profil anpassen (Strg+Eingabe) oder einen Lauf auswählen.
report-fitting-wait = Die Kennwerte erscheinen hier, sobald die Anpassung abgeschlossen ist.
report-hide = Berichtsspalte ausblenden
report-copy-tip = Bericht als tabulatorgetrennten Text für Tabellenkalkulationen kopieren
report-copy-table-tip = Tabelle als tabulatorgetrennten Text für Tabellenkalkulationen kopieren
report-normalize-tip = Diesen Lauf so transformieren, dass seine angepasste Kurve von (0, 0) bis (1, 0) verläuft. Andere Läufe und die Rohpunkte des Profils bleiben unverändert.
report-normalized-note = An der angepassten Kurve normiert und ausgerichtet. Die Rohpunkte des Profils bleiben unverändert; dieser Lauf zeigt sie transformiert an.
report-revert-tip = Diesen Lauf auf seine ursprünglichen angepassten Koordinaten zurücksetzen
report-max-dev-tip = Größter orthogonaler Abstand eines Datenpunkts zur Kurve
report-rms-dev-tip = Quadratischer Mittelwert der orthogonalen Abstände aller Datenpunkte zur Kurve
report-rounding-tip = Größter geometrischer Fehler, der allein auf die Rundung der Koordinaten zurückgeht
report-loss-x-iter-tip = Iterationen des Lösers auf der waagerechten Achse auftragen
report-loss-x-time-tip = Verstrichene Rechenzeit auf der waagerechten Achse auftragen
report-log-none-tip = Lineare Skala auf beiden Achsen
report-log-x-tip = Logarithmische waagerechte Achse, lineare senkrechte Achse
report-log-y-tip = Lineare waagerechte Achse, logarithmische senkrechte Achse
report-log-both-tip = Logarithmische Skala auf beiden Achsen
report-points-no-airfoil = Ein Profil öffnen oder erstellen, um seine Koordinaten anzuzeigen
report-points-no-fit = Das Profil anpassen, um seine Kontrollpunkte anzuzeigen
report-points-data-tip = Datenpunkte des Profils, wie geladen
report-points-cp-tip = Kontrollpunkte der angezeigten Anpassung
report-no-run-selected = Einen Lauf auswählen, um Details anzuzeigen

## Projekt-Explorer / Laufprotokoll

log-no-project = Angepasste Läufe erscheinen hier, um sie zu vergleichen, ihre Einstellungen erneut zu laden und sie als Projekt zu speichern.
log-no-match = Keine Läufe passen zu den aktuellen Filtern.
log-no-airfoil-match = Keine Profile passen zu den aktuellen Filtern.
log-chart-empty = Jeder Lauf erscheint hier als Punkt. Ein Profil anpassen, um den ersten Lauf darzustellen.
log-sweep-chart-tip = Das Diagramm folgt der laufenden Parametervariation und kehrt nach ihrem Ende zu den gewählten Achsen zurück
log-filter-hint = Läufe nach Text oder Vergleich filtern, etwa >1e-5 (RMS-Abweichung)
log-not-used-tip = Von diesem Lauf nicht verwendet
log-no-attention = Keine auffälligen Läufe
log-no-other-attention = Keine weiteren auffälligen Läufe
log-follow-newest-tip = Zum neuesten Lauf springen und neuen Läufen folgen
log-clear-filters-tip = Filtertext leeren und Filterbegriffe und Spaltenfilter entfernen
log-hide = Projekt-Explorer ausblenden (Strg+Umschalt+E)
log-copy-runs-tip = Ausgewählte Läufe mit Spaltenköpfen als tabulatorgetrennten Text kopieren (Strg+C)
log-delete-runs-tip = Ausgewählte Läufe löschen (Entf). Rückgängig über Bearbeiten > Gelöschte Läufe wiederherstellen.
log-load-settings-tip = Einstellungen des ausgewählten Laufs in die Seitenleiste laden (Eingabe oder Doppelklick)
log-view-rows-tip = Tabelle mit einer Zeile je Lauf (R; P transponiert zur Spaltenansicht)
log-view-columns-tip = Transponierte Tabelle mit einer Spalte je Lauf (P; erneut P für Zeilen)
log-view-chart-tip = Streudiagramm der Läufe über zwei gewählte Spalten (C)
log-view-switcher-tip = Zwischen Zeilen (R), Spalten (P) und Diagramm (C) wechseln
log-filter-inverted-tip = Zeigt Läufe, die nicht zu den aktuellen Filtern passen
log-column-filter-tip = Aktiver Spaltenfilter; zum Bearbeiten klicken
log-bare-comparison-tip = Ein Vergleich ohne Spalte filtert die RMS-Abweichung; zum Bearbeiten klicken
log-filter-field-tip =
    Läufe über alle Spalten und die aktiven Spaltenfilter filtern.
    Jedes Wort muss passen. Text findet Teilzeichenfolgen (etwa varpro oder toleranz).
    Vergleiche filtern die RMS-Abweichung (>1e-5, <=3e-4); =frei findet genau passende Zellen.
    Eingabe übernimmt den Filter und kehrt zur Tabelle zurück (Strg+F oder / setzt den Fokus in das Filterfeld).
log-invert-filter-tip = Filter umkehren, um nicht passende Läufe anzuzeigen
log-chart-no-values = Keiner der sichtbaren Läufe hat Werte auf beiden Achsen.
log-chart-y-tip = Spalte für die senkrechte Achse
log-chart-x-tip = Spalte für die waagerechte Achse, oder „Sortiert“, um die Läufe nach ihrem Wert auf der senkrechten Achse zu ordnen
log-no-run-to-load = Dieses Profil hat noch keinen angepassten Lauf
log-select-run-to-load = Einen Lauf auswählen, um seine Einstellungen zu laden
log-only-differences-tip = Zeilen ausblenden, deren Werte bei allen sichtbaren Läufen gleich sind
log-shown-columns-tip = Ausgeblendete Spalten über das Menü „Angezeigte Spalten“ wieder einblenden
log-reset-columns-tip = Ursprüngliche Spaltenreihenfolge wiederherstellen (Lauf, Profil, Maximale Abweichung, RMS-Abweichung, ...)
log-sort-desc-tip = Absteigend sortieren (größte zuerst)
log-sort-asc-tip = Aufsteigend sortieren (kleinste zuerst)
log-condition-tip =
    Nicht passende Werte abwählen. Eingabe übernimmt; Umschalt+Eingabe fügt stattdessen passende Werte hinzu.
    Jedes Wort muss passen. Vergleiche filtern Zahlenwerte (>1e-5, <=12, =5, !=3); =frei findet genau passende Zellen.
log-condition-hint = etwa >1e-5, <=12, =5 oder !=3
log-keep-matching-tip = Nur Werte behalten, die zur Bedingung passen (Eingabe)
log-add-matching-tip = Passende Werte auswählen (Umschalt+Eingabe)
log-profiles-tip = Profilskizze, auf die Zelle skaliert (senkrecht 1,5-fach gestreckt)

## Übergangskette

chain-same-as-continuity-tip = Die allgemeine Einstellung „Stetigkeit“ für diesen Übergang verwenden
chain-corner-override-tip = Dieser Übergang liegt auf einer Ecke der Daten und verwendet { $corner }, solange „Ecken“ aktiviert ist

## Dialoge & Optionen

dialog-about-tagline = Passt exakte B-Spline-Kurven an Profilkoordinaten für den CAD-Export an.
dialog-load-normalize-tip = Vorderkante auf (0, 0) verschieben und auf Profiltiefe 1 skalieren (Dateien in Prozent der Profiltiefe werden zuerst durch 100 geteilt)
dialog-load-align-tip = Kontur um die Vorderkante drehen, bis die Sehne auf der x-Achse liegt
dialog-load-preview-mistakes-tip = Die Linie zeigt die geladenen Punkte. Rote Ringe markieren entfernte Fehler, graue Ringe belassene Fehler. Zum Zoomen eine Zeile anklicken; Scrollen zoomt, Ziehen verschiebt.
dialog-load-preview-plain-tip = Die Linie zeigt die geladenen Punkte. Scrollen zoomt, Ziehen verschiebt.
dialog-load-toggle-all-tip = Alle Korrekturen aktivieren oder deaktivieren
dialog-load-toggle-one-tip = Diese Korrektur aktivieren oder deaktivieren
dialog-load-zoom-mistake-tip = Vorschau auf diesen Fehler zoomen; erneut klicken setzt die Ansicht zurück
dialog-naca-digits-tip = Vier Ziffern: maximale Wölbung (% der Profiltiefe), Wölbungsrücklage (Zehntel der Profiltiefe) und Dicke (% der Profiltiefe). Beispiel: 2412 hat 2 % Wölbung bei 40 % der Profiltiefe und 12 % Dicke; 0012 ist symmetrisch.
dialog-naca-closed-tip = Scharfe Hinterkante mit dem modifizierten Dickenkoeffizienten
dialog-naca-open-tip = Dünne stumpfe Hinterkante mit dem ursprünglichen NACA-Dickenkoeffizienten
dialog-naca-invalid-tip = Vier Ziffern eingeben, etwa 2412 oder 0012
dialog-cad-scale-tip = Profiltiefe des exportierten Profils in den gewählten Einheiten
dialog-cad-merge-tip = Alle Abschnitte zu einer einzigen B-Spline-Kurve zusammenfassen (Übergänge werden innere Knoten); Aus: eine Kurve je Abschnitt exportieren
dialog-cad-close-te-tip = Eine stumpfe Hinterkante mit einem geraden Linienstück schließen
dialog-save-airfoil-spacing = Kosinusverteilt, zur Vorder- und Hinterkante hin verdichtet
dialog-progress-open-cancel = Abbrechen lässt das aktuelle Projekt geöffnet.
dialog-progress-save-cancel = Abbrechen lässt das gespeicherte Projekt unverändert.
dialog-progress-splines-none = Abbrechen speichert keine der Dateien.
dialog-progress-splines-kept = Abbrechen behält die bereits geschriebenen Dateien.

prefs-mode-system-tip = Helles oder dunkles Farbschema des Betriebssystems übernehmen
prefs-temperature-tip = Grautöne der Oberfläche kühl (blau) oder warm (sandfarben) tönen; die Mitte ist neutral
prefs-neutral-tip = Auf neutrale Grautöne zurücksetzen
prefs-scroll-ms-tip = Dauer des weichen Nachlaufs beim Scrollen in Listen, Tabellen und Bereichen; „Aus“ springt sofort
prefs-zoom-ms-tip = Dauer des weichen Zoomens in Diagrammen; „Aus“ springt sofort
prefs-motion-default-tip = Auf 350 Millisekunden für das Scrollen und 650 Millisekunden für das Zoomen zurücksetzen

## Meldungsprotokoll

msg-show-explorer-tip = Projekt-Explorer einblenden (Strg+Umschalt+E)
msg-log-tip = Meldungsprotokoll dieser Sitzung
msg-log-unseen-tip =
    { $count ->
        [one] Meldungsprotokoll dieser Sitzung (1 ungelesener Fehler)
       *[other] Meldungsprotokoll dieser Sitzung ({ $count } ungelesene Fehler)
    }
msg-copy-tip = Meldungen dieser Sitzung mit Zeitstempel als tabulatorgetrennten Text kopieren
msg-no-errors = Keine Fehler in dieser Sitzung.
msg-empty = Noch keine Meldungen.

## Tastenkürzel-Fenster

keys-search-hint = Tastenkürzel oder Aktionen suchen
keys-no-match = Kein Tastenkürzel passt zu „{ $query }“.

keys-group-anywhere = Überall
keys-open-any = Profil oder Projekt öffnen
keys-open-project = Projekt öffnen
keys-new-naca = Neues NACA-Profil
keys-paste-airfoil = Profilkoordinaten einfügen
keys-save-project = Projekt speichern
keys-save-project-as = Projekt als neue Datei speichern
keys-new-project = Neues Projekt
keys-export-cad = CAD exportieren
keys-undo = Einstellungsänderung rückgängig machen
keys-redo = Einstellungsänderung wiederholen
keys-fit-report = Anpassungsbericht öffnen
keys-toggle-sidebar = Seitenleiste ein- oder ausblenden
keys-toggle-explorer = Projekt-Explorer ein- oder ausblenden
keys-focus-plots = Tastaturfokus auf das Profil, danach auf den Verlauf setzen
keys-next-attention = Nächster auffälliger Lauf
keys-prev-attention = Vorheriger auffälliger Lauf
keys-zoom-worst = Profil und Verlauf auf den ungünstigsten Punkt zoomen (erneut drücken kehrt zurück)
keys-escape-anywhere = Fixierten Punkt lösen, Vergleich beenden oder den Fokus zurück ins Laufprotokoll setzen
keys-shortcuts = Tastenkürzel anzeigen
keys-open-menu = Menü öffnen
keys-exit = Beenden

keys-group-fitting = Anpassung
keys-fit-spline = Spline anpassen (übernimmt zuerst das aktive Feld)
keys-cancel-fit = Laufende Anpassung abbrechen (schließt zuerst ein offenes Menü oder eine Einblendung)

keys-group-log = Laufprotokoll
keys-log-move = Nächster oder vorheriger Lauf (Pfeil links und Pfeil rechts in der Spaltenansicht)
keys-log-page = Um eine Seite Läufe blättern
keys-log-ends = Erster oder letzter Lauf
keys-log-range = Auswahl bis zum angesteuerten Lauf erweitern
keys-log-focus-only = Fokus bewegen, ohne die Auswahl zu ändern
keys-log-toggle = Auswahl des fokussierten Laufs umschalten
keys-log-expand = Suche oder Profil auf- oder zuklappen (Pfeil ab und Pfeil auf in der Spaltenansicht)
keys-log-load = Einstellungen des ausgewählten Laufs laden
keys-log-select-all = Alle sichtbaren Läufe auswählen
keys-log-copy = Ausgewählte Läufe kopieren
keys-log-delete = Ausgewählte Läufe löschen
keys-log-views = Zur Zeilen- oder Diagrammansicht wechseln
keys-log-pivot = Zwischen Zeilen- und Spaltenansicht wechseln
keys-log-box-select = Läufe in der Diagrammansicht per Rahmen auswählen (Strg gedrückt halten, um die Auswahl zu erweitern)
keys-log-filter = Fokus auf das Filterfeld setzen
keys-log-filter-pop = Letzten Filterbegriff entfernen
keys-log-filter-remove = Fokussierten Filterbegriff entfernen
keys-log-filter-keep = Filter übernehmen und zu den Läufen zurückkehren
keys-log-filter-clear = Filter leeren; erneut drücken kehrt zu den Läufen zurück

keys-group-column-menus = Spaltenfiltermenüs
keys-col-sort = Nach dem fokussierten Spaltenkopf sortieren
keys-col-open = Filtermenü der fokussierten Spalte öffnen
keys-col-keep = In der Bedingung passende Werte behalten
keys-col-add = In der Bedingung passende Werte hinzufügen

keys-group-points = Punktetabelle
keys-points-all = Alle Zellen auswählen
keys-points-copy = Ausgewählte Zellen kopieren

keys-group-profile = Profildiagramm
keys-profile-pan = Ansicht verschieben
keys-profile-zoom = Hinein- oder herauszoomen
keys-profile-reset = Ansicht auf das gesamte Profil zurücksetzen

keys-group-trace = Verlauf
keys-trace-step = Messcursor zur nächsten oder vorherigen Station bewegen
keys-trace-ends = Messcursor zur ersten oder letzten Station setzen
keys-trace-presets = Zoomstufen des Verlaufs (0 = gesamte Kontur, 1–3 = Seiten und Nase)
keys-trace-unpin = Fixierten Punkt lösen

keys-group-fields = Zahlenfelder
keys-field-step = Wert erhöhen oder verringern
keys-field-commit = Wert übernehmen und anpassen

keys-group-choices = Auswahlfelder und Stetigkeitsmatrix
keys-choice-move = Gewählte Option wechseln
keys-choice-open = Fokussierte Auswahlliste öffnen
keys-matrix-move = Innerhalb der Stetigkeitsmatrix bewegen

keys-group-dialogs = Dialoge
keys-dialog-accept = Standardschaltfläche auslösen
keys-dialog-cancel = Abbrechen und Dialog schließen
keys-dialog-tab = Nächstes oder vorheriges Bedienelement
keys-dialog-space = Fokussierte Schaltfläche drücken oder Kontrollkästchen umschalten
keys-dialog-copy-mistake = Hervorgehobenen Fehler in der Datei kopieren

keys-group-prefs-temp = Optionen: Farbtemperatur
keys-temp-step = Kühler oder wärmer
keys-temp-page = Größerer Schritt der Farbtemperatur
keys-temp-ends = Kühlster oder wärmster Wert
keys-temp-neutral = Auf Neutral zurücksetzen

keys-group-empty = Leeres Fenster
keys-empty-recent = Zuletzt geöffnete Datei öffnen
