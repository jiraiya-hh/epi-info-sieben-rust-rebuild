# Earlier release notes

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or endorsed it.

The notes for the latest releases are in the [README](../README.md).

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
