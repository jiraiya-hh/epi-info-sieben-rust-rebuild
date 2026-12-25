# The plan for 0.1.5 to 0.1.10

> **Kept as a record.** This plan is finished. The versions since then are
> in the [README](../README.md) and the [earlier release
> notes](release-notes.md). To learn the program, read the
> [manual](manual.md).

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or endorsed it.

Goal: a usable field tool for clinics and community programmes. Work in
small commits, each tested, as before.

## Status, 10 December 2026

Done since 0.1.9 (not released yet; notes drafted in the README):

- Chapters 13 and 14 of the user guide: no command, function or operator
  left Partial or Missing ([chapter 13](chapter-13.md), [chapter 14](chapter-14.md)).
- Performance review on 287,783 records x 47 variables: LIST from over
  5 minutes to 1.6 s, MEANS / TABLES / stratified FREQ at about 40% of
  the memory, long results drawn only where on screen
  ([benchmark](../benchmarks/large/README.md)).
- Fisher's exact test (M x N) repeatable to the last bit.
- Loose ends from the 0.1.4 reviews: see section 4.
- Code style: rustfmt and clippy, no warnings ([DEVELOPING](../DEVELOPING.md#coding-style)).

Before the next release: the owner's feature check of every tool.

Still open:

- Not yet measured: Dashboard refresh and Enter record-to-record
  navigation on a large project. The READ dialog reads the file to list
  its variables (in the background), then READ reads it again.
- Needs real machines: the Windows and macOS downloads, and the Windows
  speed comparison (protocol in DEVELOPING.md); see the Mac follow-up below.
- Later: section 5.

The sections below are the plan for 0.1.5 and later, kept as the
record of what was asked for.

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
- Closer to Epi Info 7's look where it helps (the owner, 2026-12-02; see the
  Epi Info 7 Quick Start Guide, pp. 7–21 and ch. 4):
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

From the reviews of 0.1.4; all closed by December 2026:

- Opening rules (Record/Page Before) that change a value mark the record
  changed: Epi Info 7 does the same (any ASSIGN sets `IsDirty`,
  GuiMediator.IEnterCheckCode.cs). Viewing alone changes nothing.
- Renaming a field: the Designer names the check-code lines that still use
  the old name. A form with records keeps its field names.
- Check code: bracketed names work in ASSIGN and CLEAR; a block written twice runs
  the last one, as Epi Info 7's rules replace an earlier block.
- AUTOSEARCH, QUIT, DIALOG questions and EXECUTE run (0.1.8, 0.1.9).
  GEOCODE stays out (an online service).
- Analysis: running a selection with no data open runs the program's
  first READ, then the selection, and says so.
- Dashboard recodes: overlapping ranges, the last one wins, as in
  Rule_Recode.cs.
- Location picker: an optional street map; WGS84 `.prj` files in ESRI,
  GDAL, WKT2, proj and EPSG forms.
- Still open: running the downloads on real Windows and Mac machines.

## 5. Later

Data Packager (maybe), translations (into any language; translators choose which first), more
databases. Web Survey stays out on purpose; phones are done with ODK Collect (docs/phones.md).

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

The launcher keeps a process handle for each open tool. Bringing its window to the front needs platform-specific window activation, and the desktop can decline the request.
