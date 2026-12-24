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

menu-open = Ö&ffnen...
menu-new-naca = &Neues NACA-Profil...
menu-open-folder = &Ordner mit Profilen öffnen...
menu-open-recent = &Zuletzt geöffnet
menu-save-airfoil = &Angepasstes Profil speichern (.dat)...
menu-save-spline = Sp&line speichern (.spline.dat)...
menu-save-splines = Splines &der ausgewählten Läufe speichern...
menu-export-cad = &CAD exportieren (STEP, IGES, DXF)...
menu-new-project = Neues &Projekt
menu-close-project = Projekt sc&hließen
menu-save-project = Projekt &speichern
menu-save-project-as = Projekt speichern &unter...
menu-exit = &Beenden

menu-copy-runs = Ausgewählte Läufe &kopieren
menu-delete-runs = Ausgewählte &löschen...
menu-paste-airfoil = Profil &einfügen
menu-remove-airfoil = Profil aus dem Projekt ent&fernen
menu-align = &Ausrichten
menu-preferences = &Optionen...

menu-fit-spline = &Spline anpassen
menu-cancel-fit = Ab&brechen
menu-load-settings = Einstellungen &laden
menu-restore-defaults = Standardeinstellungen &wiederherstellen
menu-live-preview = Live-&Vorschau

menu-filter-runs = Läufe &filtern
menu-clear-filters = Alle Filter &entfernen
menu-invert-filter = Filter &umkehren
menu-next-attention = &Nächster auffälliger Lauf
menu-prev-attention = &Vorheriger auffälliger Lauf
menu-rows = &Zeilen
menu-columns = &Spalten
menu-chart = &Diagramm
menu-open-all-airfoils = Alle &Profile aufklappen
menu-close-all-airfoils = Alle &Profile zuklappen
menu-open-all-searches = Alle Su&chen aufklappen
menu-close-all-searches = Alle Su&chen zuklappen
menu-only-differences = Nur Unte&rschiede
menu-shown-columns = &Angezeigte Spalten
menu-reset-column-order = Spalten&reihenfolge zurücksetzen

menu-fit-report = &Anpassungsbericht
menu-sidebar = &Seitenleiste
menu-log = &Laufprotokoll
menu-trace = &Verlauf
menu-report-column = &Berichtsspalte
menu-trace-deviation = &Abweichung
menu-trace-curvature = &Krümmung

menu-shortcuts = &Tastenkürzel
menu-about = Ü&ber
menu-check-updates = Nach &Updates suchen
menu-check-on-start = Beim &Programmstart prüfen

menu-project-empty = Das Projekt ist bereits leer
menu-one-project = Es ist nur ein Projekt geöffnet
menu-rows-columns-only = Nur in der Zeilen- und Spaltenansicht verfügbar (R, P)
menu-no-airfoil-with-runs = Noch kein Profil hat Läufe
menu-no-searches = Das Projekt enthält noch keine Suchen
menu-fitting-only = Nur in der Ansicht „Anpassung“ verfügbar
menu-columns-only-differences = Nur in der Spaltenansicht verfügbar (P)
menu-window-too-narrow-report = Das Fenster ist zu schmal für die Berichtsspalte; stattdessen die Registerkarte „Bericht“ verwenden
menu-recent-files-hint = Zuletzt geöffnete Dateien erscheinen hier

## UI-Beschriftungen — Seitenleiste & Auswahlfelder

label-airfoil = Profil
label-goal = Ziel
label-target = Kriterium
label-max-deviation = Max. Abweichung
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
toggle-sources = Gemischte Profile

prefs-appearance = Erscheinungsbild
prefs-mode = Modus
prefs-mode-system = System
prefs-mode-light = Hell
prefs-mode-dark = Dunkel
prefs-cool = Kühl
prefs-warm = Warm
prefs-neutral = Neutral
prefs-language = Sprache
prefs-language-system = System
prefs-language-system-tip = Der Sprache des Betriebssystems folgen
prefs-scrolling = Scrollen
prefs-zooming = Zoomen
prefs-transitions = Übergänge
prefs-default = Standard
prefs-runs = Läufe
prefs-off = Aus
# Ein geschütztes Leerzeichen vor der Einheit: Fluent nimmt ein gewöhnliches am Anfang weg.
prefs-ms-suffix =  Millisekunden

## Seitenleiste — Anpassungseinstellungen

sidebar-tolerance-only = Nur verfügbar, wenn „Ziel“ auf „Toleranz“ steht
sidebar-sweep-end-tip = Endwert der Parametervariation
sidebar-sweep-step-tip = Schrittweite zwischen den variierten Werten

sidebar-goal-fixed-tip = Mit der angegebenen Anzahl Kontrollpunkte je Abschnitt anpassen
sidebar-goal-tolerance-tip = Eine Anzahl Kontrollpunkte suchen, mit der das Profil innerhalb der Zieltoleranz bleibt; mit einem Kontrollpunkt weniger wird sie verfehlt
sidebar-target-max-tip = Den Abstand jedes Datenpunkts zur Kurve innerhalb der Toleranz halten
sidebar-target-rms-tip = Den quadratischen Mittelwert (RMS) der Abstände aller Datenpunkte innerhalb der Toleranz halten (einzelne Punkte dürfen sie überschreiten)
sidebar-tol-max-tip = Größter zulässiger orthogonaler Abstand eines Datenpunkts zur Kurve, bezogen auf die Profiltiefe
sidebar-tol-rms-tip = Zielwert für den quadratischen Mittelwert der orthogonalen Abstände der Datenpunkte zur Kurve, bezogen auf die Profiltiefe
sidebar-tol-auto-derived-tip = Aus den Profildaten abgeleitet; „Automatisch“ deaktivieren, um eine eigene Toleranz einzugeben
sidebar-tol-auto-tip = Toleranz aus der Anzahl der Nachkommastellen der Datei und dem geschätzten Rauschen der Punkte ableiten

sidebar-bezier-degree-locked = Im Bézier-Modus passt die Toleranzsuche den Grad gemeinsam mit den Kontrollpunkten an
sidebar-degree-tip = Polynomgrad jedes B-Spline-Abschnitts (üblich sind 3, 4 oder 5)
sidebar-count-locked = Wird während der Toleranzsuche automatisch gewählt
sidebar-count-tip = Kontrollpunkte je Abschnitt. Mehr Punkte erlauben eine genauere Anpassung, die Optimierung dauert aber länger.
sidebar-bezier-tip =
    Ein: Jeder Abschnitt ist eine einsegmentige Bézier-Kurve (Kontrollpunkte = Grad + 1); die Toleranzsuche passt Grad und Anzahl gemeinsam an.
    Aus: Grad und Kontrollpunkte sind unabhängig voneinander, sodass auch mehrsegmentige B-Splines möglich sind.
sidebar-sections-tip = Anzahl der aneinandergereihten Spline-Abschnitte. Zwei Abschnitte (Standard) trennen Ober- und Unterseite an der Vorderkante.
sidebar-one-section-no-junctions = Ein einzelner Abschnitt hat keine Übergänge
sidebar-direct-lsq-parametric = Direct LSQ verwendet stets parametrische Stetigkeit (C)
sidebar-per-junction-tip = Stetigkeit für einzelne Übergänge abweichend festlegen; zum Ändern auf ein Übergangsfeld klicken
sidebar-corners-tip =
    Eine G0-Ecke (oder C0-Ecke) an jedem Übergang erlauben, der auf einer scharfen Ecke der Daten liegt, und so Krümmungsspitzen an einer scharfen Nase verhindern.
    Aus: Die Einstellung „Stetigkeit“ gilt für jeden Übergang.

sidebar-knots-uniform-tip = Knoten im Kurvenparameter gleichmäßig verteilen
sidebar-knots-free-tip = Knotenpositionen optimieren, um die Abweichung zu verringern
sidebar-knots-spacing-locked = Nur bei freien Knoten verfügbar; gleichmäßige Knoten haben gleiche Abstände
sidebar-smoothing-tip = Gewichtung der Biegeenergie für VarPro LM (0 schaltet die Glättung ab; Standard { $default })
sidebar-param-centripetal-tip = Startparameter nach der Quadratwurzel der Punktabstände verteilen; folgt stark gekrümmten Nasen genauer
sidebar-param-arc-tip = Startparameter proportional zur Bogenlänge entlang der Datenpunkte verteilen
sidebar-optimize-junctions-tip = Jeden Übergang dorthin verschieben lassen, wo die Kurve die Punkte am besten trifft, statt ihn auf dem Datenpunkt festzuhalten

sidebar-live-minimal-tip = Diagramme erst nach Abschluss der Anpassung aktualisieren
sidebar-live-moderate-tip = Diagramme während der Anpassung einmal pro Sekunde aktualisieren
sidebar-live-detailed-tip = Diagramme während der Anpassung bei jeder Auswertung aktualisieren (langsamer)
sidebar-cancel-sweep-tip = Parametervariation abbrechen (Esc)
sidebar-cancel-airfoils-tip = Anpassung der Profile abbrechen (Esc)
sidebar-cancel-search-tip = Toleranzsuche abbrechen (Esc)
sidebar-cancel-fit-tip = Anpassung abbrechen (Esc)
sidebar-fit-tip = Spline anpassen (Strg+Eingabe)
sidebar-fit-batch-disabled = Zuerst ein Profil öffnen, um mehrere Profile anzupassen (Strg+O)
sidebar-fit-batch-tip = Alle Profile oder die ausgewählten Profile im Projekt anpassen

## Hauptbereich, Profildiagramm & Einblendungen

sheet-export-tip = Angezeigte Kurve exportieren
sheet-control-polygon-tip = Kontrollpunkte und Kontrollpolygon jedes Abschnitts einblenden
sheet-knots-tip = Knotenpositionen entlang jedes Abschnitts markieren
sheet-sources-tip = Die gemischten Profile unter der Mischung einblenden

plot-autoscale-tip = Ansicht zurücksetzen, sodass alle Daten sichtbar sind (Doppelklick ins Diagramm)
plot-worst-offscreen-tip = Der ungünstigste Punkt liegt außerhalb der Ansicht. Zum Heranzoomen klicken oder Z drücken.
plot-worst-tip = Auf den ungünstigsten Punkt zoomen (Z); erneut Z drücken, um zurückzukehren

## Verlauf

trace-axis-tip = Stationsachse entlang der Kontur, nahe der Nase gestreckt (je zur Hälfte Bogenlänge und Drehwinkel der Tangente), damit die Krümmung an der Vorderkante lesbar bleibt
trace-quantity-tip = Die im Verlauf und im Krümmungskamm angezeigte Messgröße wählen

## Bericht & Punkte

report-hide = Berichtsspalte ausblenden
report-copy-tip = Bericht als tabulatorgetrennten Text für Tabellenkalkulationen kopieren
report-copy-table-tip = Tabelle als tabulatorgetrennten Text für Tabellenkalkulationen kopieren
report-revert-tip = Diesen Lauf auf seine ursprünglichen Koordinaten zurücksetzen
report-max-dev-tip = Größter orthogonaler Abstand eines Datenpunkts zur Kurve
report-rms-dev-tip = Quadratischer Mittelwert der orthogonalen Abstände aller Datenpunkte zur Kurve
report-loss-x-evaluations-tip = Auswertungen auf der waagerechten Achse auftragen
report-loss-x-time-tip = Zeit der Anpassung auf der waagerechten Achse auftragen
report-log-none-tip = Lineare Skala auf beiden Achsen
report-log-x-tip = Logarithmische waagerechte Achse, lineare senkrechte Achse
report-log-y-tip = Lineare waagerechte Achse, logarithmische senkrechte Achse
report-log-both-tip = Logarithmische Skala auf beiden Achsen

## Laufprotokoll

log-clear-filters-tip = Filtertext leeren, Filterbegriffe und Spaltenfilter entfernen
log-hide = Laufprotokoll ausblenden (Strg+Umschalt+E)
log-show = Laufprotokoll einblenden (Strg+Umschalt+E)
log-copy-runs-tip = Ausgewählte Läufe mit Spaltenköpfen als tabulatorgetrennten Text kopieren (Strg+C)
log-delete-runs-tip = Ausgewählte löschen (Entf). { actions-restore-hint }
log-view-rows-tip = Tabelle mit einer Zeile je Lauf (R; mit P zur Spaltenansicht transponieren)
log-view-columns-tip = Transponierte Tabelle mit einer Spalte je Lauf (P; erneut P für die Zeilenansicht)
log-view-chart-tip = Streudiagramm der Läufe über zwei gewählte Spalten (C)
log-view-switcher-tip = Zwischen Zeilen (R), Spalten (P) und Diagramm (C) wechseln
log-filter-field-tip =
    Läufe über alle Spalten filtern, zusätzlich zu den aktiven Spaltenfiltern.
    Jedes Wort muss passen. Text passt auch auf Wortteile (etwa varpro oder toleranz).
    Vergleiche filtern die RMS-Abweichung (>1e-5, <=3e-4); =frei findet nur Zellen mit genau diesem Inhalt.
    Eingabe übernimmt den Filter und kehrt zur Tabelle zurück (Strg+F oder / setzt den Fokus auf das Filterfeld).
log-reset-columns-tip = Spalten auf ihre Standardreihenfolge zurücksetzen (Lauf, Profil, Maximale Abweichung, RMS-Abweichung, ...)
log-sort-desc-tip = Absteigend sortieren (größte zuerst)
log-sort-asc-tip = Aufsteigend sortieren (kleinste zuerst)
log-condition-tip =
    Nicht passende Werte abwählen. Eingabe übernimmt; Umschalt+Eingabe fügt stattdessen passende Werte hinzu.
    Jedes Wort muss passen. Vergleiche filtern Zahlenwerte (>1e-5, <=12, =5, !=3); =frei findet nur Zellen mit genau diesem Inhalt.
log-profiles-tip = Profilskizze, auf die Größe ihrer Zelle skaliert (senkrecht { $stretch }-fach gestreckt)

## Übergangskette

chain-same-as-continuity-tip = Die allgemeine Einstellung „Stetigkeit“ für diesen Übergang verwenden
chain-corner-override-tip = Dieser Übergang liegt auf einer Ecke der Daten und verwendet { $corner }, solange „Ecken“ aktiviert ist

## Dialoge & Optionen

dialog-naca-closed-tip = Scharfe Hinterkante mit dem modifizierten Dickenkoeffizienten
dialog-naca-open-tip = Dünne stumpfe Hinterkante mit dem ursprünglichen NACA-Dickenkoeffizienten
dialog-cad-scale-tip = Profiltiefe des exportierten Profils in den gewählten Einheiten

prefs-temperature-tip = Grautöne der Oberfläche kühl (blau) oder warm (sandfarben) tönen; die Mitte ist neutral
prefs-neutral-tip = Auf neutrale Grautöne zurücksetzen
prefs-neutral-why = Die Grautöne sind neutral
prefs-motion-default-tip = Auf 350 Millisekunden für das Scrollen, 650 Millisekunden für das Zoomen und 175 Millisekunden für Übergänge zurücksetzen
prefs-motion-default-why = Das sind die Standardzeiten

## Meldungsprotokoll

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

keys-group-anywhere = Überall
keys-open-any = Profil oder Projekt öffnen
keys-open-project = Projekt öffnen
keys-new-naca = Neues NACA-Profil
keys-paste-airfoil = Profil einfügen
keys-save-project = Projekt speichern
keys-save-project-as = Projekt als neue Datei speichern
keys-new-project = Neues Projekt
keys-close-project = Projekt schließen
keys-next-project = Nächstes geöffnetes Projekt anzeigen
keys-previous-project = Vorheriges geöffnetes Projekt anzeigen
keys-export-cad = CAD exportieren
keys-undo = Letzte Änderung der Anpassungseinstellungen oder der Mischung rückgängig machen
keys-redo = Zuletzt rückgängig gemachte Änderung der Anpassungseinstellungen oder der Mischung wiederholen
keys-fit-report = Anpassungsbericht öffnen
keys-toggle-sidebar = Seitenleiste ein- oder ausblenden
keys-toggle-log = Laufprotokoll ein- oder ausblenden, in der Mischung die Mischungen
keys-mode-fitting = Ansicht „Anpassung“ zeigen
keys-mode-mixing = Ansicht „Mischung“ zeigen
keys-focus-plots = Tastaturfokus auf das Profil, danach auf den Verlauf setzen
keys-next-attention = Nächster auffälliger Lauf
keys-prev-attention = Vorheriger auffälliger Lauf
keys-zoom-worst = Profil und Verlauf auf den ungünstigsten Punkt zoomen (erneut drücken, um zurückzukehren)
keys-escape-anywhere = Fixierten Punkt lösen, Vergleich beenden oder den Fokus zurück auf das Laufprotokoll setzen
keys-preferences = Optionen öffnen
keys-shortcuts = Tastenkürzel anzeigen
keys-open-menu = Menü öffnen
keys-exit = Beenden

keys-group-fitting = Anpassung
keys-fit-spline = Spline anpassen (übernimmt zuerst das aktive Feld)
keys-cancel-fit = Laufende Anpassung abbrechen (schließt zuerst ein offenes Menü oder eine Einblendung)

keys-group-log = Laufprotokoll
keys-log-move = Nächster oder vorheriger Lauf (Pfeil links und Pfeil rechts in der Spaltenansicht)
keys-log-page = Lauf eine Seite weiter unten oder oben
keys-log-ends = Erster oder letzter Lauf
keys-log-range = Auswahl bis zum angesteuerten Lauf erweitern
keys-log-focus-only = Fokus bewegen, ohne die Auswahl zu ändern
keys-log-toggle = Auswahl des fokussierten Laufs umschalten
keys-log-expand = Suche oder Profil auf- oder zuklappen (Pfeil ab und Pfeil auf in der Spaltenansicht)
keys-log-expand-all = Alle Suchen oder alle Profile auf- oder zuklappen (Strg+Pfeil ab und Strg+Pfeil auf in der Spaltenansicht)
keys-log-load = Einstellungen des ausgewählten Laufs laden
keys-log-select-all = Alle sichtbaren Läufe auswählen
keys-log-copy = Ausgewählte Läufe kopieren
keys-log-delete = Ausgewählte löschen
keys-log-views = Zur Zeilen- oder Diagrammansicht wechseln
keys-log-pivot = Zwischen Zeilen- und Spaltenansicht wechseln
keys-log-box-select = Läufe in der Diagrammansicht per Rahmen auswählen (Strg gedrückt halten, um die Auswahl zu erweitern)
keys-log-filter = Fokus auf das Filterfeld setzen
keys-log-filter-pop = Letzten Filterbegriff entfernen
keys-log-filter-remove = Fokussierten Filterbegriff entfernen
keys-log-filter-keep = Filter übernehmen und zu den Läufen zurückkehren
keys-log-filter-clear = Filter leeren; erneut drücken, um zu den Läufen zurückzukehren

keys-group-mixes = Liste der Mischungen
keys-mixes-move = Nächste oder vorherige Mischung öffnen (Pfeil links und Pfeil rechts in der Spaltenansicht)
keys-mixes-page = Mischung eine Seite weiter unten oder oben öffnen
keys-mixes-ends = Fokus auf die erste oder letzte Mischung setzen (Pos1 und Ende in der Spaltenansicht öffnen sie)
keys-mixes-range = Auswahl bis zur angesteuerten Mischung erweitern
keys-mixes-focus-only = Fokus bewegen, ohne die Auswahl zu ändern
keys-mixes-toggle = Auswahl der fokussierten Mischung umschalten
keys-mixes-open = Fokussierte Mischung öffnen
keys-mixes-select-all = Alle sichtbaren Mischungen auswählen
keys-mixes-copy = Ausgewählte Mischungen kopieren
keys-mixes-delete = Ausgewählte Mischungen löschen
keys-mixes-rows = Zur Zeilenansicht wechseln
keys-mixes-pivot = Zwischen Zeilen- und Spaltenansicht wechseln
keys-mixes-filter = Fokus auf das Filterfeld der Mischungen setzen

keys-group-weights = Diagramm der Gewichte
keys-weights-step = Fokussiertes Gewicht um { $step } ändern oder den mittleren Griff um { $step } verschieben
keys-weights-page = Fokussiertes Gewicht um { $step } ändern oder den mittleren Griff um { $step } verschieben
keys-weights-ends = Kleinster oder größter Wert des fokussierten Gewichts (Pos1 auf dem mittleren Griff: gleiche Gewichte)

keys-group-column-menus = Spaltenfiltermenüs
keys-col-sort = Nach dem fokussierten Spaltenkopf sortieren
keys-col-open = Filtermenü der fokussierten Spalte öffnen
keys-col-keep = Zur Bedingung passende Werte behalten
keys-col-add = Zur Bedingung passende Werte hinzufügen

keys-group-points = Punktetabelle
keys-points-move = Nächste oder vorherige Zeile
keys-points-cell = Nächste oder vorherige Zelle
keys-points-page = Zeile eine Seite weiter unten oder oben
keys-points-ends = Erster oder letzter Punkt
keys-points-range = Auswahl bis zur angesteuerten Zelle erweitern
keys-points-all = Alle Zellen auswählen
keys-points-copy = Ausgewählte Zellen kopieren

keys-group-profile = Profildiagramm
keys-profile-pan = Ansicht verschieben
keys-profile-zoom = Hinein- oder herauszoomen
keys-profile-reset = Ansicht auf das gesamte Profil zurücksetzen

keys-group-trace = Verlauf
keys-trace-step = Messcursor zur nächsten oder vorherigen Station bewegen
keys-trace-ends = Messcursor auf die erste oder letzte Station setzen
keys-trace-presets = Vordefinierte Ausschnitte des Verlaufs (0 = gesamte Kontur, 1–3 = Seiten und Nase)
keys-trace-show = Fixierten Punkt im Profil anzeigen
keys-trace-unpin = Fixierten Punkt lösen

keys-group-fields = Zahlenfelder
keys-field-step = Wert erhöhen oder verringern
keys-field-commit = Wert übernehmen und anpassen
keys-field-drop = Eingabe verwerfen und Wert behalten

keys-group-choices = Auswahlfelder und Stetigkeitsmatrix
keys-choice-move = Gewählte Option wechseln
keys-choice-open = Fokussierte Auswahlliste öffnen
keys-matrix-move = Innerhalb der Stetigkeitsmatrix bewegen

keys-group-dialogs = Dialoge
keys-dialog-accept = Standardschaltfläche auslösen
keys-dialog-cancel = Abbrechen und Dialog schließen
keys-dialog-tab = Nächstes oder vorheriges Bedienelement
keys-dialog-space = Fokussierte Schaltfläche drücken oder Kontrollkästchen umschalten
keys-dialog-row = Nächste oder vorherige Zeile in einer Liste von Dateien oder Fehlern
keys-dialog-row-far = Zeile eine Seite weiter unten oder oben, oder erste oder letzte Zeile, in einer Liste von Dateien oder Fehlern
keys-dialog-page = In einem langen Text oder einer Liste seitenweise blättern
keys-dialog-ends = Zum Anfang oder Ende eines langen Textes oder einer Liste (nicht beim Tippen)
keys-dialog-copy-mistake = Hervorgehobenen Dateifehler kopieren

keys-group-messages = Meldungsprotokoll
keys-messages-line = Zeilenweise scrollen
keys-messages-page = Seitenweise scrollen
keys-messages-ends = Neueste oder älteste Meldung

keys-group-prefs-temp = Optionen: Farbtemperatur
keys-temp-step = Kühler oder wärmer
keys-temp-page = Größerer Schritt der Farbtemperatur
keys-temp-ends = Kühlster oder wärmster Wert
keys-temp-neutral = Auf neutrale Grautöne zurücksetzen

keys-group-empty = Leeres Fenster
keys-empty-recent = Zuletzt geöffnete Datei öffnen
