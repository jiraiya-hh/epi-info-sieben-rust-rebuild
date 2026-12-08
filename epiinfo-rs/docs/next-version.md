# Next version (after 0.1.8)

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or endorsed it.

Goal: a usable field tool for clinics and community programmes. Work in
small commits, each tested, as before.

## Done in v0.1.8: Nutritional Anthropometry

The Dashboard growth chart (one child's visits against the 5th, 50th and
95th percentiles) and the historical NCHS 1977/78 reference shipped in
v0.1.8. See the [AnthStat notes](anthstat.md).

## Next round: complete the partial Analysis commands

From the [chapter 13 checklist](chapter-13.md) (24 work, 30 partial). Small
commits, each checked against the guide and CDC's code:

- FREQ: wildcard exclusions. TABLES: several exposures in one command.
- MEANS: STRATAVAR and OUTTABLE. LOGISTIC: NOINTERCEPT. GRAPH: WEIGHTVAR.
- WRITE: Excel output. Then the remaining partial rows in the checklist
  (KMSURVIVAL, COXPH, REGRESS, LIST, SET, DIALOG and others), one option
  at a time. DEFINE DLLOBJECT stays out (Windows DLLs).

Later idea (not planned): StatCalc in the browser through WebAssembly —
static hosting, no server, data stays on the user's device.

## Next round: performance review

Review the Rust workspace, including shared data readers, statistics, and each desktop tool. Start with the reported Analysis lag.

- Benchmark a release build on synthetic data with 287,783 rows and 47 columns. Include numbers, text, dates and missing values. Record file format, hardware, elapsed time and peak memory.
- Time file selection, first READ, Run all and Run selection separately. Compare a one-column FREQ before and after SELECT. Check whether the window still responds while the file opens.
- Trace repeated reads and copies first. The READ dialog loads data to list variables. FREQ constructs the selected dataset twice. Check which other commands share those paths, then inspect Dashboard refresh, Enter navigation and result rendering.
- Make small fixes where measurements show a cost. Repeat the same benchmarks and compare counts, row order, missing values and statistical results. Record before and after figures and run Gate G.

## 1. Clinic template (ready-made, fully editable)

A template people add and then change: rename, add, remove fields, edit
lists and rules. Two forms in one project, linked as Epi Info 7 links its
Nutrition project (one patient, many visits).

**Patients** — one record per person

| Field | Type | Notes |
|---|---|---|
| PatientID | Uppercase text, required | The clinic's own ID, searched with Find. Must be unique in the form (check before saving). |
| PatientName | Text | |
| Sex | Coded list | `M- Male`, `F- Female` (codes stored, as Epi Info's comment-legal). |
| DateOfBirth | Date, optional | When known, age is worked out from it. |
| RegistrationDate | Date, required | Starts as today. |
| AgeValue | Number | Age as told when the date of birth is not known. |
| AgeUnit | List | `Years`, `Months`, `Days`. Children under 2 in months, babies under 1 month in days (WHO/IMCI practice). |
| AgeYears, AgeMonths | Calculated numbers | Age at registration from DateOfBirth and RegistrationDate, else from AgeValue and AgeUnit. Analysis uses these, never the free pair. |
| HeadVillage | Codes | Top level of the address list (village tract, or the local name for it). Choosing it narrows the next list. |
| SubVillage | Codes | Narrowed by HeadVillage; narrows Village. |
| Village | Codes | Narrowed by SubVillage; fills VillageID. |
| VillageID | Text, filled | The code for analysis and maps (stable even if a name is spelled differently). |
| NewVillage | Text, shown only if "Other / new village" is chosen | Each address list has that entry, so entry never stops for an unlisted village. A supervisor later adds the village to the list with its ID (Load from file or the Designer) and can update those records. Analysis shows them as "Other", with a list of the names to add. Free typing straight into the list is not allowed: it would create spelling duplicates with different IDs. |
| Visits | Related form button | Opens this patient's visits. |

**Visits** — many per patient, linked to the patient record

| Field | Type | Notes |
|---|---|---|
| VisitDate | Date, required | Starts as today. |
| ChiefComplaint | Multiline text | Free text, as said. |
| ClinicalDiagnosis | Multiline text | What the clinician writes, in their own words. |
| DiagnosisCode | Codes | The standard diagnosis for reporting; fills DiagnosisName. A second optional pair can be added by the user. |
| DiagnosisName | Text, filled | |
| FollowUpDate | Date, optional | Check: on or after VisitDate. |
| Notes | Multiline text | |

The address and diagnosis lists ship as short examples, meant to be
replaced with the programme's own lists (see 2).

What this gives for analysis: by place (VillageID, and up the hierarchy),
by disease (DiagnosisCode for reporting, ClinicalDiagnosis to read), and over time per patient (PatientID through
the visits). A malaria programme adds its own fields (RDT result,
species, treatment) to Visits.

## 2. Load lists from a file

In the Form Designer, for list and Codes fields: **Load from file…**
(`.csv`, `.xlsx`, `.ods`), choose the column(s), preview, then load.
Loading again **adds new entries and keeps existing ones**, so old
records stay valid. Deleting entries stays manual; the guidance is to
rename an outdated entry (for example "… (old code)") rather than delete it.

## 3. Clean, readable interface

Clarity over decoration: tired eyes, cheap screens, sunlight, Burmese
script. Learn from Apple's principles (clarity, space, one consistent
system), not its look.

- Theme switch as plain words, `Light | Dark | Auto` (Auto follows the
  system), the choice highlighted, in place of the sun/moon/monitor icons;
  the same in every window, next to the text-size setting.
- A text-size setting (Normal / Large / Larger) for every tool, base about
  15–16 px, following the system's scaling.
- Contrast: all text at least WCAG AA (4.5:1) in light and dark; an
  optional high-contrast theme for sunlight. No pale-grey-on-grey hints.
- One spacing grid (8 px steps): same margins and paddings everywhere.
- Calmer toolbars: main actions visible, the rest in a "More" menu; form
  labels in one column with aligned inputs.
- A clear focus ring on the field being typed in; a clear saved /
  not-saved mark.
- Results as real tables (aligned numbers, light row stripes), the plain
  text view kept.
- Myanmar and other scripts: enough line height; the fallback font sized
  to match.
- Closer to Epi Info 7's look where it helps (owner, 2026-12-02; see the
  Quick Start Guide, /home/hein-htet/Documents/HHLN/MyOldProjects/07_EpiInfo7/Evaluation_EpiInfo7QuickStartGuide_022.pdf,
  pp. 7–21 and ch. 4):
  - field-type picker with small icons, as in Epi Info 7's list;
  - group boxes with a title and a chosen number of columns (2–3), like
    the guide's "Demographics" group; no free drag-and-drop placement;
  - Dashboard: "Defined variables" (recodes) as a left side panel and
    "Data filters" as a right side panel, leaving a clean canvas;
  - font: one family, Noto Sans (OFL), regular for text and bold for
    headings, replacing both Poppins and Lato; Noto Sans Myanmar beside it
    for Burmese. Ship the OFL licence; drop the old font files and their
    licences. (Epi Info 7's Segoe UI cannot be redistributed.)
- Check every window with --screenshot, light and dark, at each text
  size, before release.

## 4. Small fixes and loose ends

From the reviews of 0.1.4 (all open, none blocking):

- An existing record's opening check-code rules (Record/Page Before) can
  mark it changed just by viewing it; check what Epi Info 7 does first.
- Renaming a field does not update a form's own Epi Info check code; warn
  the designer which lines need attention.
- Check code: bracketed names in ASSIGN/CLEAR targets; a block written
  twice (only the first runs); compare with CDC fixtures.
- Check code not yet run: AUTOSEARCH (useful for duplicate PatientID),
  QUIT, DIALOG that asks for a value, EXECUTE, GEOCODE (needs a
  user-chosen provider and consent).
- Analysis: running a selected line with no data open (no READ yet this
  session) runs the program's first READ line first, then the selection,
  and says so; today it stops with "READ required".
- Dashboard recodes: overlapping ranges (last one wins); compare with
  Epi Info.
- Location picker: a street map underneath (opt-in, needs internet once);
  accept more `.prj` spellings of WGS84 for shapefiles.
- Run the Windows and macOS downloads on real machines; record the
  Windows speed comparison (protocol in DEVELOPING.md).

## 5. Later

Data Packager (maybe), translations (Burmese first welcome), more
databases. Web Survey and the Android companion stay out on purpose.

## Mac field test follow-up

A tester used the v0.1.6 browser download on macOS 15.7 (Apple Silicon).
Standalone tools launched. The launcher could not find its sibling apps under
App Translocation. The next package puts all four tools inside the launcher.
Test a fresh browser download from Downloads and Applications on a Mac,
including all six launcher buttons, recent projects and an old .mdb project.
Check Run all and Clear with VoiceOver. Intel and older macOS versions still
need hands-on testing.

The tester compared Analysis and StatCalc with R on 120 records, including
missing values. All reported comparisons agreed at the displayed precision.
Dashboard, maps, nutrition, Enter, survival and matched logistic were outside
that comparison.

Other suggestions for later review include notarization, a disk image and icon,
recent data files and sheets, locating a moved READ source, and copying results
as tables.
