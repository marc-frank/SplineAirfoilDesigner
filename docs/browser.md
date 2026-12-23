# The browser version

The same app runs in the browser, built to WebAssembly and published on
GitHub Pages with every release that is no pre-release:
<https://marc-frank.github.io/SplineAirfoilDesigner/>. Chrome and Edge
give it the most (opening and saving files in place, folders); other
browsers open files with the picker or by dropping them and save as
downloads. How it is built: [building.md](building.md#the-browser-version).

In the browser:

- Fits run in a web worker ([`crates/spline-airfoil-designer-worker`](../crates/spline-airfoil-designer-worker)),
  so the page stays responsive with the live preview. One worker is kept
  between fits and started with the page (starting one takes 30 to 300 ms,
  as long as a fit); Cancel ends it, keeps what it reported as the desktop
  keeps a fit it stops (of a tolerance search the fits it finished, else
  the best step) and starts the next. The worker sends a step's curves at
  most every 30 ms, and the best step is the one of the lowest error among
  those that came with their curves; the desktop keeps the best of all its
  steps. The next worker that a page left open over a release starts is of
  the new version: the page gives it no fit, and says to save the project
  and reload the page. Fits use one thread there, so free-knot fits are
  slower than on the desktop, and the Detailed live mode draws as often as
  it can instead of after every step. The worker also measures each fit's
  report (and the reports of a search's earlier fits) and sends them with
  the fit, so the page does not measure them. What an opened project's runs lack is
  measured by the page itself, a few milliseconds of each frame, as it has
  no threads of its own.
- The main wheel zooms the profile and trace. The thumb wheel pans
  sideways or scrolls across the run log. Both keep fractional
  movement. The app counts 100 browser pixels or three lines as one
  default step. On Windows, Chrome scales the distance using the system's
  vertical and horizontal wheel settings. The browser does not say whether
  a touchpad or a wheel scrolls, so a touchpad is treated as a wheel, glide
  included.
- Pinch with two fingers to zoom the profile, trace or a chart. The plot
  keeps the point between your fingers in place.
- In Chrome and Edge, files are opened and saved through the File System
  Access API: Save writes over the opened project, recent files reopen,
  a folder of airfoils opens, and the splines of the selected runs are
  saved into a folder. Other
  browsers open with the file picker (several files at once) or by
  dropping files or a folder on the page and save as downloads.
- Save project as asks where to save before it writes, while the click
  still lets the page show the picker. Chrome and Edge empty the chosen file
  as soon as it is chosen, so a Save as that is then cancelled or fails
  leaves that file empty, and the status line says so; as that file may be
  the one that held the project, the project then counts as not saved.
  The page emptied that file itself, so the next Save does not take it for
  one that something else wrote.
  Save over the opened project leaves it as it was when cancelled, as on
  the desktop. Where something else wrote the file since the page read it
  or last saved it (another tab, another program), Save leaves it as it was
  and asks first, once the project is written: Replace saves over it, Save
  as... elsewhere. The browser finishes a save in its own time; when it
  does, the save counts for the project it was of, as it was when the save
  began, whatever the page shows by then.
- The tab shows the window's title: the project's name, with an asterisk
  while it is not saved.
- File > Export runs as Parquet is not in the browser version's menu: the
  page leaves the Parquet writer out (it is desktop code, as is the Python
  module's `runs_table`).
- A file has one entry under Open recent, however often it is opened. An
  entry whose file is gone leaves the list; where the browser is not
  allowed to read it, the status line says so and it stays.
- Of several files, or of a folder, those the browser cannot read are
  listed as not read, with why; the others open.
- Edit > Paste airfoil reads the clipboard where the browser allows it;
  Ctrl+V pastes also where it does not.
- Where the app cannot be loaded (the connection was lost, say), the page
  says so in place of "Loading".
- Hosted somewhere else, the site must be served over https (or from the
  computer itself): over plain http a browser gives a page neither the
  clipboard nor offline use, and Chrome and Edge no files in place.
- The page asks before it is closed with unsaved runs or while the browser
  has yet to finish saving the project, works offline after one visit, and
  can be installed as an app. Offline it is the last release that was kept
  whole: a release whose files did not all arrive is not used. It carries the same typeface as the desktop
  app, B612 (SIL Open Font License), so it looks the same.
