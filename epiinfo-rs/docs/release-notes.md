# Earlier release notes

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or endorsed it.

The notes for the latest releases are in the [README](../README.md).

## Release notes for 0.2.0

Work offline at a clinic and send records to the base later; combine
clinic files; make a Table 1; reshape and clean data; connect to a shared
server with encryption; lay out forms faster. Plus every fix from the
0.1.20 Mac test.

**Clinics and the base (shared PostgreSQL projects)**
- *Take a local copy* of a shared form in Enter, with or without its
  records, and keep entering with no internet. *Send to the server* shows
  a preview (new, changed, needing a check), backs up, and sends in one
  step: all or nothing. Sending twice never doubles a record.
- When a record changed at both the clinic and the base, the base keeps
  its version and lists it. The base compares both side by side and
  chooses. The base can set sending hours that every clinic sees.
- *Update the local form* brings a changed form to the clinic and keeps
  its records and unsent edits.
- *Set up this computer as the base* (Create Forms) makes the database, a
  clinic login with only the rights it needs, and shows the address to
  give clinics.
- Connections to another computer are encrypted by default (choose under
  **Security**). Tailscale addresses count as encrypted. Passwords are no
  longer kept in saved addresses or the recent list.
- The guide has step-by-step pages for the base, the clinic and checking
  clinic records.

**Analysis**
- `TABLE1 Age Sex BY Ill` makes the summary table of a paper: n (%) or
  mean (SD) / median [IQR] by group, optional p-values; numbers checked
  against R gtsummary.
- Combine files: `READ {clinic_*.xlsx} SOURCE=Clinic` stacks files with the
  same columns, skips empty and repeated heading rows, and lists rows that
  look shifted instead of guessing. A dialog does it with buttons.
- `RESHAPE LONG|WIDE`, `KEEP`, `DROP`, `RENAME`; `CLEANNAMES`,
  `REMOVE EMPTY`, `DUPLICATES`, `EXCELDATE()` (each with a dialog).
- Dates: `DMY`, `MDY`, `YMD`, `FLOORDATE`, `ADDMONTHS`, `WEEKDAY`,
  `QUARTER`, and `FORMAT` patterns such as `dd mmm yyyy`.
- `RELATE` names unmatched keys and warns when a lookup key repeats
  (`UNIQUE` stops); `MERGE ... APPEND` lists skipped keys. Merge and Relate
  have dialogs.
- Large stratified `TABLES` are fast (400,000 rows in well under a second);
  exact limits for big tables only with `EXACT=ON`. Stop now interrupts a
  running calculation. Wide numbers in REGRESS, LOGISTIC and MEANS keep a
  space.
- New page: [Coming from R](docs/coming-from-r.md), each command next to
  its R function.

**Form Designer**
- Arrange: line up, space evenly, same width or height (it names the
  reference box). Arrow keys nudge, Shift+arrow by a grid step. Ctrl+C,
  Ctrl+V, Ctrl+D. Ungroup. Undo for a just-added question. Fit page.

**Fixes from the Mac test**
- Projects made by older versions keep their layout in Enter. An
  impossible date (31/02/2020) is marked when you leave the box.
- Cmd-Q asks about unsaved work; the Dashboard asks too. Dashboard web
  pages show the same confidence limits as the screen, print 50 line-list
  rows with a count of the rest, and keep charts whole.
- Excel-to-form keeps Min/Max, Range and simple "Show only if" rules and
  lists what it could not use.
- Dates look the same everywhere; DESCRIBE rounds its numbers; facility
  names show on map hover; many layout fixes in Enter, Design form and
  Analysis.

## Release notes for 0.1.20

See how long Analysis takes, stop a long run, spot what Sieben adds to
Epi Info 7, and make several forms from one workbook.

**Analysis**
- While a program runs, the status line shows the command and a clock:
  "Running FREQ (line 4)… 3.2 s". Stop (or Esc, Ctrl+.) stops it between
  commands and keeps the output so far. At the end: "Ran 12 commands in
  1.84 s".
- `SET TIMING = ON`, or Tools → Show time per command, adds each command's
  time to the output, like psql's `\timing`. `epi run --timing` does the
  same on the command line.
- A small NEW tag in the command tree marks commands Epi Info 7 does not
  have (Describe, T-Test, Nearest, Space-time clusters, Box Plot, Normal
  Q-Q, Map (Points), Hide/Unhide) and commands where Sieben adds options or
  output (hover to see what is new).

**Enter**
- "From a spreadsheet…" with an Excel workbook of several sheets makes one
  form per sheet: tick the sheets, name the forms. Empty sheets are skipped.
- The Form Designer's Properties panel can be dragged narrower or wider;
  its long rows wrap.

## Release notes for 0.1.19

A Dashboard you can arrange, epidemiology on the map, and a quick look at
any dataset.

**Dashboard**
- Drag a card by its title to move it; drag its bottom-right corner to
  resize it. Cards snap to a grid and never overlap. Saved dashboards keep
  their layout; narrow windows show one column. More → Auto-arrange puts
  cards back at their default sizes.
- Web pages keep the card widths on wide screens and use one column on
  small screens and in print. Epi Info 7 dashboards (.cvs7) keep their
  gadgets' positions and sizes.

**Maps**
- Facilities from their own file (CSV with latitude/longitude, or point
  shapefile, GeoJSON, KML) as squares over case points or shaded areas.
- Distance to the nearest facility: a new Defined variable, or `NEAREST`
  in Analysis.
- Rates per population from the boundary file's own attribute (per 100 to
  100,000), with optional empirical Bayes smoothing for small areas
  (checked against R `spdep::EBest`).
- Rings of a chosen radius around each facility, with the number of
  records inside each.
- Hotspots: Getis-Ord Gi* shades hot and cold areas at 90, 95 and 99%
  (checked against R `spdep::localG`).
- Space-time clusters: cases within, say, 1 km and 14 days get a cluster
  number and a table; "Ring each group" circles each cluster on the map.
  `CLUSTERS` in Analysis.

**Analysis**
- `DESCRIBE`, like R's skim() and summary(): missing values, complete %,
  mean, SD, quartiles and a small histogram for numbers; top values for
  text; yes/no counts; date ranges. `DESCRIBE … BY group` splits it by
  group.
- `DISPLAY DBVARIABLES` previews the first five values of each variable,
  like glimpse().
- New commands carry a small NEW tag in the command tree.

## Release notes for 0.1.18

Fixes from a tester on macOS and from daily use: nothing typed is lost,
Epi Info 7 forms keep their layout, and numbers read the same way
everywhere.

- Analysis asks to save an unsaved program before it closes, and keeps
  what you type in a recovery file that comes back the next time.
- Epi Info 7 forms keep their designed layout in the Form Designer and in
  Enter, even when a field carries no Sieben placement mark.
- p-values are written as R writes them everywhere: 0.02134, 1.23e-05,
  < 2.2e-16.
- MEANS shows each group's mean with its 95% confidence interval, and the
  t-test names its groups ("No minus Yes").
- A 2 x 2 table with a zero cell says why the cross-product odds ratio is
  Undefined while the MLE one is Infinity.
- Analysis: Graphs come before Statistics; Normal Q-Q is in Graphs;
  Linear Regression has a tick for residual plots. The predictor list says
  "tick one or more", shows what is in the model, and has a search box.
- Analysis: Heading, Note, Save output to a file, Run another program,
  Ask a question and Settings open small windows with plain words.
- Printed output keeps a table, a list or a graph whole on one page when
  it fits.
- Enter shows dates in the order set in Display, names an impossible date
  (31/02/2020) as you leave the box, and warns, gently, about a date after
  today. Dates from Access are stored as the day only.
- Form Designer: Align in column lines up the boxes as well as the
  questions; the field-type menu opens in front of the New field card.
- Dashboard: the variable list is taller and has a search box. Column
  charts have wider bars, bigger labels and the count on each bar.
- StatCalc: Print and Save as picture are buttons above the result.
- Times are local, not UTC (Dashboard "Updated", Enter's Now button).
- Create Maps opens while the Dashboard is open.
- macOS: Cmd-W and Cmd-Q close the window. Every program's Help has the
  User guide and the Command reference. The Mac notes say how to let the
  epi command-line tool run.

## Release notes for 0.1.17

Small things asked for while using it: pickers where you had to type, a
Designer page you can zoom like a web page, and a calmer start window.

- Analysis: T-Test opens a dialog. Pick the first and second measurement
  from the number variables; it writes `TTEST Before After` for you.
- Analysis: the Graph dialogs take an X-axis label and a Y-axis label
  (XTITLE, YTITLE), as well as the title. A pie has no axes, so no labels.
- Form Designer: Ctrl + mouse wheel zooms the page, as in a web browser.
  Ctrl + = and Ctrl + − do the same; Ctrl + 0 goes back to 100%. The Zoom
  box shows the size.
- Recent files live in each tool, as in Epi Info 7: Analysis READ has
  Recent data sources, the Dashboard has Recent beside Open…, and Enter
  keeps its own list.
- The start window is shorter: the name, Open a project… at the top
  right, the six tools, and the grey of Analyze Data running down to the
  footer.

## Release notes for 0.1.16

Sieben in Spanish, French and Portuguese, Epi Info 7 maps and templates,
epidemiology on the map, and an egret of its own.

- A new icon, a little egret, on every window, the menus and the Windows
  and Mac apps. The start window carries a one-line egret that writes
  "epi"; tool titles sit level with their icons, and the Analyze Data band
  runs across the window.
- Dashboard opens Epi Info 7 maps (.map7) as point and shaded-area cards.
  Save keeps them as a .pgm beside the original. Street backgrounds stay
  off until you choose them.
- Maps: dot density (one dot = N records, inside each area), rings of
  R km around a group such as Facility ("12 of 40 records within 5 km"),
  and time playback, a slider and ▶ that step a points map by day, week
  or month.
- Languages: Tools → Options → Language shows Sieben in Spanish, French
  or Portuguese, or from your own language table (a CSV; Export language
  table gives one to fill in). All five programs: buttons, menus, dialogs
  and messages, in Epi Info 7's own words where it has them. Commands,
  field names and statistics without an Epi Info 7 wording stay English.
- Form Designer: Add a template takes Epi Info 7 templates (.xml) too:
  their questions, choices, layout and check code. Anything that cannot
  come over is named.
- Dashboard adds Combined frequency, Rates and Aberration detection cards.
  Rates can use groups, conditions and multipliers. Aberration detection
  flags days more than two standard deviations above their baseline.
  Opening an Epi Info 7 dashboard brings over combined-frequency and rates
  gadgets, including their filters.

## Release notes for 0.1.15

Epi Info 7 files and habits, brought closer: data packages, dashboards,
check code written by choosing, and a child's growth chart from Enter.

- Enter sends and receives Epi Info 7 data packages (.edp7): encrypted,
  with a password, and with fields such as names left out. Epi Info 7
  opens the packages Sieben makes; this is checked with CDC's own code.
- A record that cannot be saved now shows why, in red, on the form, and
  Enter goes to that field.
- A Check Code window in the Form Designer: choose a field and Before,
  After or Click, then a command (Assign, Hide, If, Set Required…). It
  writes the line as Epi Info 7 does, so there is no code to learn.
  SET-REQUIRED and SET-NOT-REQUIRED now work in Enter.
- Dashboard opens Epi Info 7 dashboards (.cvs7): filters, defined
  variables, and frequency, table, means, line list and chart gadgets come
  over as cards. Anything else is named, with its place on the canvas.
- Form Designer: font size has up and down arrows, and the text on the
  page changes size as you click.
- Enter: More → Growth chart for this child. From a child's record, or
  one of its visits, the Dashboard opens with that child's visits on a
  WHO growth chart.
- Enter: Bring in records shows what would happen first: how many records
  are added, updated or left as they are. Choose to update changed records
  or add new ones only.
- Analysis: Print the output, and bookmark (☆) a result to keep it at
  the top of History during a briefing.

## Release notes for 0.1.14

More statistics checked against R, a Form Designer that feels like a
drawing tool, and a start window as plain as Epi Info 7's.

- **More statistics in Classic Analysis**, each checked against R:
  - normal Q–Q plots (`GRAPH … GRAPHTYPE="Normal Q-Q"`) and the
    Shapiro–Wilk test in MEANS;
  - residual plots after REGRESS (`RESIDUALS`), as R's `plot(lm)`;
  - Tukey HSD after a MEANS with groups: each pair of groups, with
    adjusted p-values and 95% confidence intervals;
  - a partial F-test for each categorical predictor in REGRESS;
  - effect sizes: Cohen's d for paired data, η² for one-way ANOVA,
    Cramér's V in TABLES;
  - a bootstrap confidence interval for Spearman's rho, seeded so the same
    data give the same interval.
- **The Form Designer page.** Guides and snapping as in draw.io while you
  move or resize a field; the page gets the most room; Properties sit
  beside it; right-click adds a field where you clicked. Print a blank form
  from Enter.
- **The start window, as Epi Info 7's.** Four tiles and the Analyze Data
  band in a small window, white with a light grey. Nutritional
  anthropometry moved to **Tools**: Epi Info 7 has no start button for it.
- **A cleaner look.** White and neutral grey instead of a blue tint; one
  app bar in every tool; Lucide icons; striped result tables you can copy
  as text.
- **Smaller things.** Every tool has Help → About and Tools → Options.
  Enter imports Epi Info 7 records with a preview, and opens at the first
  record. Classic Analysis has Back, Next and History for this session's
  output, and Print Program. Linear Regression now heads Advanced
  Statistics, as in Epi Info 7. In StatCalc, right-click a result to print
  it or save it as a picture.

## Release notes for 0.1.13

Forms made in Epi Info 7 now look and work as they did there.

- **Form Designer page, as in Epi Info 7.** Fields keep their stored sizes,
  fonts and colours; group boxes have titles; a page's background colour or
  picture shows, in Enter too. Select several fields (drag a box, or
  Ctrl-click) to move, align, size, copy, cut, paste or group them; Undo and
  Redo cover it all. Format menu: Page Setup, Grid Settings, Background,
  default fonts. Tab order as in Epi Info 7. Fit width fills the window;
  Preview opens the page in the browser.
- **Command Buttons work.** Epi Info 7's buttons are kept and drawn, and a
  click runs the button's check code: page buttons, the Hansen's disease
  hand and foot chart. Check code can colour a group box.
- **Forms in their own fonts.** The computer's Segoe UI or Microsoft Sans
  Serif where it has them, else Selawik (Segoe UI's open-source twin) or
  Noto Sans sized to fit. Text stays inside its boxes.
- **A calmer look everywhere.** A light blue theme; the Selawik font
  (Burmese in Noto Sans Myanmar). The start window is laid out like Epi Info
  7's, with an Analyze Data band, Lucide icons and a Credits page. No CDC
  artwork is used.
- **Closer to Epi Info 7.** Classic Analysis names its commands as Epi Info
  7 does (Frequencies, Linear Regression…), with a Graphs folder for each
  chart type. Right-click the Dashboard to add a gadget. Enter lists pages
  on the left, with Epi Info 7's toolbar. StatCalc shows results only, no
  hover notes.

## Release notes for 0.1.12

- Chi square for trend can read exposure scores, cases and controls from a CSV or spreadsheet file, or from pasted rows.
- In StatCalc, hover over a statistical term for a short explanation.
- Nutritional anthropometry opens in its own window. StatCalc lists the eight statistics calculators.
- The Form Designer groups field types into tiles when adding or editing a field.
- Analysis adds Clear to the Program toolbar. Undo restores the program and its file name.
- The Form Designer makes a new project from a name and a folder; no more typing a full path. Analysis guide: docs/analysis-explained.md.
- Analysis explains when to remove angle brackets around a variable name.
- SELECT with variable names but no condition says it needs one, with an example, and points to LIST.

## Release notes for 0.1.11

For field teams:

- **Bring in records** now handles whole projects. Forms that exist only in
  the other copy come across with their records. Grid rows join their
  parent record. Linked forms keep their links. It all happens in one step,
  so a problem leaves the project as it was.
- **Pick lists:** tab to a list and type a letter to pick a choice; type it
  again for the next match.
- **Faster on large projects:** Find in Enter takes seconds, not most of a
  minute; the Dashboard refreshes and opens faster; Analysis reuses the
  READ preview instead of reading the file twice.

For analysis:

- `REGRESS … RESIDUALS` draws residuals against fitted values and a normal
  Q–Q plot, to check the model.
- Hover over a command in Analysis to see what it does, with an example.
- A **command reference** puts every Analysis command and function beside
  Epi Info 7, says where they differ, and links to the page in CDC's guide
  ([docs/commands.html](docs/commands.html)).

Tidier screens:

- The start window sits in the middle of the screen.
- The Form Designer's three columns no longer overlap; long field names end
  in "…".
- Enter shows one notice at a time, and the path box shows the file name
  (the full path on hover).
- The Dashboard's two Open buttons are now "Open…" (data) and
  "Open dashboard…".

If something goes wrong:

- After a crash, the next start offers the report to read or copy, or a
  GitHub issue draft. Help → Report a problem does the same. The report
  holds where the program failed, not your data.

## Release notes for 0.1.10

For field teams:

- **Back up project** (Enter → More) writes a dated copy, to a USB stick if
  you like. A note appears when there has been no backup for a week.
- **Bring in records** adds the records from a copy of the project used on
  another laptop. Records match by their ID, so doing it twice adds
  nothing; the copy saved last wins; a backup is made first. A record whose
  patient ID is already used is left out and named, for you to check.
- **Export to Excel** writes a form's records with Yes/No and list labels,
  not codes.
- **Dates the local way:** Display → Typing dates (DD/MM/YYYY, MM/DD/YYYY or
  YYYY-MM-DD). The box shows the date in words, such as "10 Dec 2026", so it
  can't be misread. Projects always store YYYY-MM-DD.
- **Outbreaks:** `TABLES Food1 Food2 … ILL` ends with one attack-rate table
  for all foods. The Form Designer's **+ Case classification** adds
  Confirmed, Probable, Suspected and Not a case.

From a field test on a Mac, with Epi Info 7's EColi project:

- Leaving a record that isn't saved (for the Dashboard, a map or the
  designer) asks Save, Don't save or Cancel. Nothing is saved or refused
  silently.
- A checkbox left unticked counts as No, as in Epi Info 7, so check code
  such as EColi's fever warning works.
- Imported Epi Info 7 forms no longer run off the right edge.
- Open… takes Epi Info 7 projects and says where the copy went.
- A red message goes as soon as the field is fixed.
- Analysis: RECODE on one line; commands from the list never split a line;
  no long decimal tails (3, not 3.0000000000000004); LOGISTIC columns stay
  apart; graphs fit the window; a box plot by STRATAVAR puts the groups
  side by side; the READ dialog remembers the last file.
- The start window doesn't open a second copy of a tool that is open.
- A form made from a spreadsheet shows its fields before it is made.

Also:

- Large files: a LIST of 287,783 records takes under 2 seconds (it took
  minutes), and commands use far less memory
  ([benchmark](benchmarks/large/README.md)).
- Fisher's exact test on larger tables gives exactly the same p-value
  every time.
- The pin picker can show a street map underneath (your choice).
- The code follows one style throughout, with no warnings from Rust's
  checker.

Earlier releases: [docs/release-notes.md](docs/release-notes.md).

## Release notes for 0.1.9

- Opens Epi Info 7 projects as they are: `.prj` project files and Access 2007 `.accdb` as well as `.mdb`. CDC's own sample programs run from start to end.
- Every Classic Analysis command in the user guide's chapter 13 now works: RUNPGM from a project, IF blocks with any command, DEFINE scopes, TYPEOUT styles, SET STATISTICS levels, DISPLAY OUTTABLE and more. Every function and operator in chapter 14 works too ([chapter 14 checklist](docs/chapter-14.md)).
- COXPH time functions (`AGE :LN(STIME):`) fit the extended Cox model, in commands and in the COXPH dialog (Extended terms); checked against R `coxph(tt = )`.
- DELETE works as in Epi Info 7, with a clear warning and a backup copy made first.
- Enter's check code can ask questions (DIALOG), close the form (QUIT) and check for duplicates (ISUNIQUE); all 26 coded CDC sample forms are read in full.
- Matched pairs show both the exact and the mid-p exact value; results that differ from Epi Info 7 are listed in one table, each with the reason.
- Our own code is now under MIT or Apache-2.0; CDC-derived parts stay Apache-2.0.

## Release notes for 0.1.8

- Dashboard can plot growth across visits. Nutrition adds the historical NCHS growth reference.
- Analysis handles large datasets more efficiently. SELECT lets you pick a variable by name.
- Enter can search for duplicate records with AUTOSEARCH. Analysis adds field groups, printing through the browser's Print dialog, and commands for deleting files and tables.

## Release notes for 0.1.7

- On Mac, drag Epi Info Sieben.app into Applications. The launcher and all four tools travel together.
- Analysis shows the loaded data and selected count, separates totals from observation counts in MEANS, marks tied modes, and clarifies regression labels and Mac shortcuts.

## Release notes for 0.1.6

The StatCalc calculator list now scrolls above the Display button so you can reach every calculator at larger text sizes.

## Release notes for 0.1.5

- Start a clinic project with one Patients record per person and linked Visits. Patient IDs are unique. The patient form records age at registration, and the visit form keeps the clinician's words beside a reporting code.
- Load list choices from CSV, XLSX or ODS in Designer. Preview the columns and add entries while keeping earlier choices.
- Use Display to choose text size, theme and high contrast. Designer supports column groups. Dashboard has separate panels for defined variables and filters.
- Analysis can summarize real variables, resize the variable list, and show frequency counts and exact 95% limits together. Analysis and Dashboard can draw grouped box plots.

## Release notes for 0.1.4

Nutritional anthropometry scores a visit offline with WHO 2006, WHO 2007
or CDC 2000. Open it from the start window or StatCalc. Enter and Analysis
run saved ZSCORE and PFROMZ expressions. The final Epi Info 7 Classic
Analysis source disabled these functions; its Enter interpreter kept them.

Enter runs check code from Epi Info 7 forms, supports cascading Codes lists,
and can print a form with its records. Saving a record includes its grid rows
and parent link in one transaction. If a save fails, Enter keeps the edit.
Check code can read field expressions containing Burmese and other Unicode text.

The Dashboard adds recoded, expression and conditional variables, card filters,
regression cards, and area and scatter charts. It checks filters before saving.
Maps can show case clusters and points over shaded areas. To add streets, click
**Show street background** on the map card. Opening a saved map starts offline.
Built-in country boundaries match country names and ISO codes. A point
layer can colour records by group. In Enter, click a map to preview a
location, then accept it to fill both coordinate fields.
