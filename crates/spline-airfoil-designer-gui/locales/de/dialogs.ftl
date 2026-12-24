# SplineAirfoilDesigner: deutsche (de) Texte für Dialoge und Fenster: Optionen, NACA, Lade- und Ordnerdialoge, Info, Tastenkürzel, Farbschema, Rückfragen (Fluent).
#
# Jede Id in dieser Datei beginnt mit "dialogs-"; Ids sind über alle
# .ftl-Dateien eindeutig (ein Test schlägt bei Wiederholung fehl).
# Textregeln wie in main.ftl.

## Schaltflächen aller Dialoge

dialogs-cancel = Abbrechen
dialogs-close = Schließen

## Der Ladedialog (eine Profildatei)

dialogs-read-title-mistakes = Fehler im Profil
dialogs-read-title-paste = Profil einfügen
dialogs-read-title-open = Profil öffnen
dialogs-load-corrected = Korrigiert laden
dialogs-load-as-read = Unverändert laden
dialogs-load = Laden
dialogs-airfoil-not-loaded = Abgebrochen: Das Profil wurde nicht geladen
dialogs-airfoils-not-loaded = Abgebrochen: Die Profile wurden nicht geladen

dialogs-align = An Daten ausrichten
dialogs-align-tip =
    Das Profil mit der Vorderkante bei (0, 0) und der Hinterkante bei (1, 0) zeigen: verschoben, waagerecht gedreht und auf Profiltiefe 1 skaliert.
    Die Punkte werden wie eingelesen gespeichert: „Ausrichten“ im Laufprotokoll oder unter „Bearbeiten“ ändert das jederzeit oder setzt es zurück.
# Das Kästchen des Fensters für mehrere Dateien, für alle zusammen.
dialogs-align-all = Alle Profile an Daten ausrichten
dialogs-align-all-tip =
    Jedes Profil der Liste mit der Vorderkante bei (0, 0) und der Hinterkante bei (1, 0) zeigen: verschoben, waagerecht gedreht und auf Profiltiefe 1 skaliert.
    Die Punkte werden wie eingelesen gespeichert: „Ausrichten“ im Laufprotokoll oder unter „Bearbeiten“ ändert das jederzeit oder setzt es zurück.
dialogs-points = Punkte

dialogs-read-holds =
    { $source } enthält { $count ->
        [one] { $count } Punkt
       *[other] { $count } Punkte
    }, { $decimals ->
        [0] als ganze Zahlen geschrieben
        [one] mit 1 Nachkommastelle geschrieben
       *[other] mit { $decimals } Nachkommastellen geschrieben
    }.

dialogs-mistakes-none-checked =
    { $source } enthält { $count ->
        [one] { $count } Fehler, an dem die angepasste Kurve eine Schleife bilden oder umkehren würde
       *[other] { $count } Fehler, an denen die angepasste Kurve eine Schleife bilden oder umkehren würde
    }. Ohne aktivierte Korrektur wird das Profil unverändert geladen.
dialogs-mistakes-checked =
    { $source } enthält { $count ->
        [one] { $count } Fehler, an dem die angepasste Kurve eine Schleife bilden oder umkehren würde
       *[other] { $count } Fehler, an denen die angepasste Kurve eine Schleife bilden oder umkehren würde
    }. Die aktivierten Korrekturen entfernen { $removed } der { $all } Punkte des Profils.

dialogs-skipped-lines =
    { $count ->
        [one] Zeile { $first } enthält Ziffern, aber kein x-y-Paar, und wird daher ausgelassen.
       *[other] { $count } Zeilen enthalten Ziffern, aber kein x-y-Paar, und werden daher ausgelassen; die erste ist Zeile { $first }.
    }

dialogs-line = Zeile
dialogs-mistake = Fehler
dialogs-make-all-tip = Alle Korrekturen vornehmen oder keine
dialogs-make-one-tip = Diese Korrektur vornehmen
dialogs-show-in-preview-tip = In der Vorschau anzeigen; erneut klicken, um wieder das ganze Profil zu sehen

dialogs-preview-mistakes =
    Die Linie verbindet die geladenen Punkte. Kreuze markieren die Punkte, die die aktivierten Korrekturen entfernen, Ringe die verbliebenen Fehler. Eine Zeile anklicken, um dorthin zu zoomen; zum Zoomen scrollen, zum Verschieben ziehen.
dialogs-preview-plain = Die Linie verbindet die Punkte so, wie sie geladen werden. Zum Zoomen scrollen, zum Verschieben ziehen.

dialogs-no-chord = Die Punkte haben keine Sehne: Ihre Enden liegen am weitesten auseinander.
dialogs-chord-level = Die Sehne ist { $length } lang und waagerecht.
dialogs-chord-turned = Die Sehne ist { $length } lang und um { $degrees } Grad gegen die Waagerechte geneigt.

## Der Ladedialog für mehrere Dateien

dialogs-load-many-title = Profile öffnen
dialogs-load-airfoils =
    { $count ->
        [one] { $count } Profil laden
       *[other] { $count } Profile laden
    }
dialogs-none-read = Keine der Dateien konnte gelesen werden
dialogs-file = Datei
dialogs-mistakes = Fehler
dialogs-not-read = Nicht gelesen
# Unter der Liste: wie viele ihrer Dateien Fehler enthalten und wie viele nicht gelesen wurden.
dialogs-files-with-mistakes =
    { $mistakes ->
        [one] { $mistakes } Datei enthält Fehler
       *[other] { $mistakes } Dateien enthalten Fehler
    }
dialogs-files-not-read =
    { $unread ->
        [one] { $unread } Datei wurde nicht gelesen
       *[other] { $unread } Dateien wurden nicht gelesen
    }
dialogs-files-with-mistakes-and-not-read =
    { dialogs-files-with-mistakes }, { $unread ->
        [one] { $unread } wurde nicht gelesen
       *[other] { $unread } wurden nicht gelesen
    }
dialogs-file-tip =
    { $source } enthält { $count ->
        [one] { $count } Punkt
       *[other] { $count } Punkte
    }
dialogs-file-tip-mistakes =
    { $source } enthält { $count ->
        [one] { $count } Punkt
       *[other] { $count } Punkte
    } und hat { $mistakes } Fehler
dialogs-unread = { $reason }. Diese Datei wird nicht geladen.

## Fortschrittsdialoge

dialogs-reading-airfoils-title = Profile werden geöffnet
dialogs-open-project-title = Projekt öffnen
dialogs-save-project-title = Projekt speichern
dialogs-save-splines-title = Splines speichern
dialogs-reading = { $name } wird gelesen
dialogs-writing = { $name } wird geschrieben
dialogs-files =
    { $count ->
        [one] { $count } Datei
       *[other] { $count } Dateien
    }
dialogs-reading-files =
    { $count ->
        [one] { $files } wird gelesen
       *[other] { $files } werden gelesen
    }
dialogs-writing-splines =
    { $count ->
        [one] { $count } Spline-Datei wird in { $folder } geschrieben
       *[other] { $count } Spline-Dateien werden in { $folder } geschrieben
    }
dialogs-project-leaves = „Abbrechen“ lässt das Projekt unverändert.
dialogs-save-leaves = „Abbrechen“ lässt { $name } unverändert.
dialogs-splines-leave-none = Bei „Abbrechen“ wird keine der Dateien gespeichert.
dialogs-splines-leave-written = Bei „Abbrechen“ bleiben die geschriebenen Dateien erhalten.
dialogs-percent = { $percent } %

## Angepasstes Profil speichern

dialogs-save-airfoil-title = Angepasstes Profil speichern
# $mix: yes bei einer Mischung, die nicht angepasst wurde.
dialogs-save-airfoil =
    { $mix ->
        [yes] Die Kurve der Mischung { $name } als Koordinaten in einer .dat-Datei speichern.
       *[no] Die angepasste Kurve von { $name } als Koordinaten in einer .dat-Datei speichern.
    }
dialogs-save-airfoil-run = Die angepasste Kurve von { $name }, Lauf { $run }, als Koordinaten in einer .dat-Datei speichern.
dialogs-points-per-side = Punkte je Seite
dialogs-points-per-side-tip = Zur Vorder- und Hinterkante hin dichter verteilt
dialogs-points-note =
    { $count ->
        [one] { $count } Punkt
       *[other] { $count } Punkte
    } insgesamt, zur Vorder- und Hinterkante hin dichter
dialogs-choose-file = Datei auswählen...

## Neues NACA-Profil

dialogs-naca-title = Neues NACA-Profil
dialogs-naca-create = NACA { $code } erstellen
dialogs-naca-create-airfoil = NACA-Profil erstellen
dialogs-naca-digits = Ziffern
dialogs-naca-digits-tip =
    Vier Ziffern (etwa 2412): maximale Wölbung (% der Profiltiefe), Wölbungsrücklage (Schritte von 10 %) und Dicke (% der Profiltiefe).
    Fünf Ziffern (etwa 23012): Entwurfsauftriebsbeiwert (Schritte von { $lift }), Wölbungsrücklage (Schritte von 5 %), 0 einfach oder 1 mit S-Schlag, und Dicke (% der Profiltiefe).
dialogs-trailing-edge = Hinterkante
dialogs-naca-closed = Geschlossen
dialogs-naca-open = Offen
dialogs-naca-why = Vier oder fünf Ziffern eingeben, etwa 2412 oder 23012
dialogs-naca-type-digits = Vier oder fünf Ziffern legen Skelettlinie und Dicke fest.
dialogs-naca-flat = NACA { $code }: keine Dicke und keine Wölbung, eine gerade Linie entlang der Sehne.
dialogs-naca-camber-line = NACA { $code }: keine Dicke, nur die Skelettlinie mit { $camber } % Wölbung bei { $position } % der Profiltiefe.
dialogs-naca-symmetric = NACA { $code }: symmetrisch, { $thickness } % Dicke.
dialogs-naca-symmetric-position = NACA { $code }: symmetrisch, { $thickness } % Dicke. Ohne Wölbung hat die zweite Ziffer keine Wirkung.
dialogs-naca-symmetric-camber = NACA { $code }: symmetrisch, { $thickness } % Dicke. Für { $camber } % Wölbung muss die zweite Ziffer 1 bis 9 sein.
dialogs-naca-cambered = NACA { $code }: { $camber } % Wölbung bei { $position } % der Profiltiefe, { $thickness } % Dicke.
# Fünf Ziffern: $lift der Entwurfsauftriebsbeiwert („0,3“).
dialogs-naca-lift = NACA { $code }: Entwurfsauftriebsbeiwert { $lift }, Wölbung bei { $position } %, { $thickness } % Dicke.
dialogs-naca-lift-reflexed = NACA { $code }: Entwurfsauftriebsbeiwert { $lift }, S-Schlag, Wölbung bei { $position } %, { $thickness } % Dicke.
dialogs-naca-lift-line = NACA { $code }: keine Dicke, Skelettlinie, Auftriebsbeiwert { $lift }, Wölbung bei { $position } %.

## CAD exportieren

dialogs-cad-title = CAD exportieren
# $mix: yes bei einer Mischung, die nicht angepasst wurde.
dialogs-cad-what =
    { $mix ->
        [yes] Die Kurve der Mischung { $name } als exakte B-Splines exportieren.
       *[no] Die angepasste Kurve von { $name } als exakte B-Splines exportieren.
    }
dialogs-cad-what-run = Die angepasste Kurve von { $name }, Lauf { $run }, als exakte B-Splines exportieren.
dialogs-cad-format = Format
dialogs-cad-format-note = { $format }, als { $suffix }-Datei geschrieben
dialogs-cad-units = Einheiten
dialogs-cad-unit-inch = Zoll
dialogs-cad-chord = Profiltiefe
dialogs-scale = Maßstab
dialogs-cad-multiplied = Die Koordinaten werden mit { $factor } multipliziert
dialogs-cad-sections = Abschnitte
dialogs-cad-merge = Abschnitte zu einer Kurve zusammenfassen
dialogs-cad-merge-tip = Alle Abschnitte zu einer einzigen B-Spline-Kurve zusammenfassen (Übergänge werden zu inneren Knoten); ohne diese Option wird je Abschnitt eine eigene Kurve exportiert
dialogs-cad-close-te = Stumpfe Hinterkante mit einer Linie schließen
dialogs-cad-export = Exportieren...

## Einen Auftrag aus mehreren Anpassungen abbrechen

dialogs-keep-fitting = Anpassung fortsetzen

## Über

dialogs-about-title = Über { $app }
dialogs-about-line = Passt exakte B-Splines für CAD an Profilkoordinaten an.
dialogs-version-browser = Version { $version }, im Browser
dialogs-version-browser-copy = { $app } { $version }, im Browser
dialogs-version-desktop = Version { $version }, { $system }, { $bits }-Bit
dialogs-version-desktop-copy = { $app } { $version }, { $system }, { $bits }-Bit
dialogs-copy-version = Version kopieren: { $text }
dialogs-copied-version = Version kopiert
# Die Zeile der Fehlertabelle einer Datei, die Strg+C kopiert hat.
dialogs-copied-mistake = Zeile der Fehlertabelle kopiert
# Der Link im Info-Fenster öffnete sich nicht; $address ist seine Adresse.
dialogs-page-failed = Die Seite ließ sich nicht öffnen: { $reason }. Die Adresse lautet { $address }.
dialogs-licence = Lizenz
dialogs-source = Quellcode
dialogs-fonts = Schriftarten
dialogs-fonts-b612 = B612, unter der SIL Open Font License 1.1
dialogs-show-licence = Lizenz einblenden
dialogs-hide-licence = Lizenz ausblenden

## Update

dialogs-update-title = Update
dialogs-update-available = { $app } { $version } ist verfügbar. Installiert ist { $current }.
dialogs-update-no-notes = Zu dieser Version gibt es keine Versionshinweise.
dialogs-update-no-file = Diese Version enthält keine Datei für diesen Computer.
dialogs-downloading = { $name } wird heruntergeladen
dialogs-try-again = Erneut versuchen
dialogs-open-release-page = Release-Seite öffnen
dialogs-later = Später
dialogs-download-failed = Das Herunterladen ist fehlgeschlagen: { $reason }. Erneut versuchen oder die Datei von der Release-Seite herunterladen.

## Optionen

dialogs-prefs-title = Optionen
dialogs-prefs-mode-system-tip = Helles oder dunkles Farbschema des Betriebssystems übernehmen
dialogs-prefs-temperature = Farbtemperatur
dialogs-prefs-cool-by = Kühl { $amount }
dialogs-prefs-warm-by = Warm { $amount }
dialogs-prefs-motion = Animation
dialogs-prefs-scroll-ms-tip = Dauer des weichen Scrollens in Listen, Tabellen und Bereichen; bei „Aus“ springt die Ansicht sofort
dialogs-prefs-zoom-ms-tip = Dauer des weichen Zoomens in Diagrammen; bei „Aus“ springt die Ansicht sofort
dialogs-prefs-transition-ms-tip = Dauer der Übergänge für Menüs, Bereiche, Auswahlen und Kurven; bei „Aus“ erfolgen Änderungen sofort
dialogs-prefs-profiles = Profilskizzen
dialogs-prefs-profiles-show = Profilskizzen im Laufprotokoll einblenden

## Tastenkürzel

dialogs-shortcuts-title = Tastenkürzel
dialogs-shortcuts-none = Keine Taste und keine Aktion passt zu „{ $filter }“.
dialogs-shortcut-row = { $action }: { $key }

## Die Schalter der Legendenleiste und ihre Einblendungen

dialogs-overlay-curve-tip = Splinekurve einblenden (Pfeil anklicken für die Abtastdichte)
dialogs-overlay-curve-settings = Darstellung der Kurve
dialogs-overlay-curve-density-tip = Anzahl der Auswertungspunkte je Abschnitt. Bei höheren Werten bleibt die Kurve auch bei starker Vergrößerung glatt.
dialogs-overlay-comb-tip = Krümmungskamm entlang der Kurvennormalen in den Farben der Seiten einblenden (Pfeil anklicken für Messgröße, Maßstab und Dichte)
dialogs-overlay-comb-settings = Darstellung des Krümmungskamms
dialogs-overlay-comb-compressed-tip = Große Krümmungswerte logarithmisch stauchen (wie im Verlauf), damit die Vorderkante sichtbar bleibt
dialogs-overlay-comb-linear-tip = Jeden Zahn streng proportional zu seinem Wert zeichnen
dialogs-overlay-comb-auto-tip = Automatisch skalieren, sodass der mittlere Zahn (Median) bei jeder Zoomstufe 8 Punkt lang ist
dialogs-overlay-comb-fixed-tip = Feste Zahnlänge je Werteinheit, bezogen auf die Profiltiefe (in allen Läufen gleich; „Gestaucht“ skaliert oberhalb von 1 logarithmisch)
dialogs-overlay-comb-scale-tip = Zahnlänge je Werteinheit, bezogen auf die Profiltiefe, bei einem Profil der Profiltiefe 1
dialogs-overlay-deviation-tip = Orthogonale Abweichungen der Punkte, von der Kurve nach außen aufgetragen, einblenden; Rot markiert Punkte außerhalb der Toleranz (Pfeil anklicken für den Maßstab)
dialogs-overlay-deviation-settings = Darstellung der Abweichung
dialogs-overlay-deviation-auto-tip = Automatisch skalieren, sodass die Toleranz (oder die größte Abweichung) bei jeder Zoomstufe 14 Punkt lang ist
dialogs-overlay-deviation-fixed-tip = Abweichungen und Toleranzband um den festen Faktor unten überhöhen
dialogs-overlay-deviation-scale-tip = Überhöhungsfaktor für Abweichungen und Toleranzlinie (1 ist maßstäblich)
dialogs-overlay-points-tip = Krümmungsextrema (Punkte) und Wendepunkte (Ringe) markieren; Pfeil anklicken für die Krümmung der Daten im Verlauf
dialogs-overlay-points-settings = Darstellung der Krümmungspunkte
dialogs-overlay-data-curvature-tip = Diskrete Krümmung der Daten aus Kreisen durch je 3 Punkte im Verlauf einblenden; zeigt Rauschen oder Tippfehler als Streuung um die Kurve
dialogs-density = Dichte
dialogs-quantity = Messgröße
dialogs-law = Skalenart
dialogs-compressed = Gestaucht
dialogs-linear = Linear
dialogs-auto = Automatisch
dialogs-fixed = Fest
dialogs-fixed-scale = Fester Maßstab
dialogs-comb-teeth-tip = Zähne je Abschnitt
