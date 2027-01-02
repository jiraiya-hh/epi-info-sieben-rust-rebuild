# Epi Info Sieben usability walkthrough

> **Kept as a record.** This is a review of 22 December 2026 (version 0.2.0).
> The windows have changed since. For the program of today, read the
> [manual](manual.md).

Run 4 review for a district health officer familiar with Epi Info 7. **Screen** marks observations from the running apps. **Code** marks click paths, tooltips, errors and recovery behavior traced through the source. I used screenshot startup options and prepared programs to reach review states. Typing, clicking, form edits, record saves and Dashboard's Save action were assessed from code. All launches used a temporary EPIINFO_HOME, a copy of the Cholera project where applicable, and light theme. The Excel-style CSV was hand-written with a header and four records.

The desktop produced 1920×1013 PNGs. The request to resize a review window was declined, so notes for **1366×768** are layout estimates from the screenshots and scroll/wrap behavior in the source. Fixes keep the existing text sizes, zoom and CDC visual style. Use the existing 8-point spacing grid, alignment, distinct zones and plain words. **S** is a local label or layout change, **M** spans a pane or workflow, and **L** changes shared behavior or a larger interaction.

## A. Analysis · Cholera frequencies and cross-tabulation

Source: `apps/analysis/src/lib.rs`, `dialogs.rs`.

| Step and first place to look | What happened | Problem | Suggested fix | Size |
| --- | --- | --- | --- | --- |
| 1. Top-left **Read data…** → **Choose…** → select the copied .db → **Form / table** → **Insert & Run**. | **Code:** Selecting the file looks inside automatically. Select Questionnaire explicitly. **Screen:** The prepared READ showed Questionnaire, 66 records and 68 variables. | The first decision after choosing a file is expressed as program editing. **Insert** previews fields, while **Insert & Run** runs the program. The two effects are easy to confuse. | Put **Load data** beside the file and form selection. Move **Add command to program** into a secondary command zone. | M |
| 2. **Statistics** → **Frequencies** → choose `Q3Sex` → **Insert & Run**. | **Screen:** The Fields list and program show `Q3Sex` and the run reports three commands. The pane is already scrolled past the frequency when the cross-tab completes. **Code:** Frequencies uses a variable selector and generates FREQ. | The question appears as a stored field name. The generated **FREQ** line competes with the action the user came to perform. | Show “Sex · Q3Sex” where project prompts exist. Put the generated command below a divider and label the primary action **Run frequency**. | M |
| 3. **Statistics** → **Tables** → choose `Q59Boil` (drinking-water preparation) for **Exposure**, `Q8Ill` for **Outcome** → **Insert & Run**. | **Screen:** The prepared TABLES ran and displayed 33 in each outcome column, 66 total, plus association measures. The dialog says “To finish: choose the exposure” and disables both actions until ready. | **TABLES: cross-tabulation**, **Stratify by**, **Weight** and **PSU (cluster)** share the main form with the two choices. On first use, the user can easily reverse the risk factor and illness. | Put **Risk factor (exposure)** and **Illness or other outcome** first. Collapse survey and grouping options under **More options**. | S |
| 4. Look in **Output** for both results and ways to keep them. | **Screen:** The final view starts at the bottom half of TABLES, with the Program pane taking much of the height. **Code:** Output sticks to the bottom. The ☆ bookmarks a run for History. **ROUTEOUT** is a report-file command surfaced as **Save output to a file** in the command menu. | Earlier results and even the latest table heading are above the fold. At 768 px the bottom editor further reduces the result area. The star could mean favorite, save or mark. Output export and scripted export are separate routes. | Add links to the frequency and cross-tab headings and let the editor collapse. Label the star **Bookmark** alongside History. Keep scripted export with program tools. | M |

## B. Enter · Save a new record after an impossible date

Source: `apps/enter/src/lib.rs`, `model.rs`.

| Step and first place to look | What happened | Problem | Suggested fix | Size |
| --- | --- | --- | --- | --- |
| 1. **Open…** → copied .db → **Questionnaire** → **Enter data**. Look for **New Record**. | **Screen:** The copy opened on a blank **New record (0 saved)** with four pages on the left. **Code:** **New Record** or Ctrl+N starts a new record from an existing record. | **New Record**, four arrow-only navigation buttons, **Save** and **Delete** share the toolbar with reporting and mapping. The initial “0 saved” for the form also looks inconsistent with Analysis showing 66 under the same displayed form name. The copy contains an empty Questionnaire table and a populated Cholera table. | Give entry and save actions their own group, label previous/next near the record counter, and show the exact record source when a project carries multiple record tables. | M |
| 2. Click **Questionnaire No.**, **Date**, **Sex** and **Ill?** and fill them. Use sample values, with `31/02/2001` for Date, then leave the box. | **Screen:** Date shows **DD/MM/YYYY** and the page marks required prompts with an asterisk. **Code:** The positioned date widget skips the inline “Not a real date: check the day and month” feedback used by the flowing layout. | On this imported form the bad value can look accepted until Save. The date mask suggests order but gives no example of a valid entry. | Keep the form positions and surface immediate invalid-date feedback in a reserved strip next to or just below the active field. Include a valid example in the displayed date order. | M |
| 3. **Save** → correct Date to `28/02/2001` → **Save** again. Follow any additional required-field prompts. | **Code:** Save refuses invalid values, retains the draft and jumps to the first invalid field, including another page if necessary. The status starts **Not saved** and summarizes up to three errors. Successful Save reports the record position. Moving records can also save, as the Save tooltip explains. | The field and status are far apart. On a shorter viewport, a multi-page form depends on the jump and scroll to reveal the field. A user watching the field can miss the status or the successful retry. | Keep the jump. Put the field-specific repair and **Saved** confirmation in a stable zone beside Save. Mark pages that still have errors. | M |

## C. Designer · Add one text field

Source: `apps/enter/src/lib.rs`, `canvas.rs`, `design.rs`.

| Step and first place to look | What happened | Problem | Suggested fix | Size |
| --- | --- | --- | --- | --- |
| 1. **Design form** → select **Personal Specification** in **Pages**. Scan the canvas toolbar for Add. | **Screen:** The main toolbar shows Format, page size, Tabs, Fit width, Preview and Undo/Redo. The visible hint says “Drag around questions to select them.” **Code:** Its hover says “Right-click to add a field.” The outline also has an **+ Add field** route. | The most direct creation gesture is a hover hint on a selection label. The outline extends past the visible list, which is already clipped at the larger capture size. At 768 px an add control reached through the scroll area is easier to miss. | Put **Add field** in a fixed canvas action strip next to the page name. Let the next click place the field and retain the right-click shortcut. | M |
| 2. Right-click an empty canvas spot → keep **Text** → type “Interviewer initials” → **Add** or Enter. | **Screen:** The quick card shows the input preview and Question, Name, Required, Add and More. **Code:** Name is suggested from Question. Add writes the field and the quick card can move down for another. | The card can cover nearby questions and placement context. **Name** and “from the question” leave the distinction between form prompt and analysis name implicit. | Label the input **Question shown on form** and the generated value **Variable name**. Keep the Add row visible and move the card away from nearby questions when space is tight. | M |
| 3. Confirm the field on the canvas. If Add fails, correct the draft or use **More…** for Properties. | **Code:** Quick add displays “Not added yet: [error]. More… has every setting.” Properties provides **Add to page** and “To finish: [reason]” with advanced settings in a scroll area. | The quick-card error points to all settings even for an ordinary prompt/name problem. In Properties, the commit button sits below settings in the scrolling panel. | Place errors beside the field they refer to. Keep **Add to page** and the result of that action in a fixed footer. | S |

## D. Dashboard · Epi curve, frequency, save and reopen

Source: `apps/dashboard/src/lib.rs`, `model.rs`.

| Step and first place to look | What happened | Problem | Suggested fix | Size |
| --- | --- | --- | --- | --- |
| 1. **Data → Open…** → copied .db → **Questionnaire**. | **Code:** The empty canvas also has **Open data…**. The source row offers a form selector after read. **Screen:** 66 records and Questionnaire appear in the source row above the cards. | The file box truncates the name. **Open…** and **Open dashboard…** are on neighboring rows and open different kinds of files. | Label **Open data…** consistently. Keep file, form and record count together with enough room for the basename, and keep dashboard file actions in a separate row. | S |
| 2. **Add card → Chart** → card pencil if settings are closed → choose **Epi Curve**, Date `Q9Onset`, 1 day. | **Code:** Chart settings select the graph type, date and interval. **Screen:** The prepared Dashboard renders daily onset counts. | Epi Curve is nested under Chart. The card's pencil and × have no visible text. The raw `Q9Onset` name is less recognizable than “If yes, date of onset.” | Offer **Epi curve** directly in Add card. Use **Edit card** and a labeled menu for removal, and display the form prompt next to its variable name. | M |
| 3. **Add card → Frequency** → choose `Q3Sex`. | **Screen:** Frequency shows Female 38, Male 28, total 66 beside the curve. The rightmost CI column is already close to the edge. **Code:** Frequency settings call the selector **Variable**. | On a 1366×768 layout the side-by-side arrangement has less room for the frequency columns and chart tick labels. The card header uses the database name. | Let cards stack at the narrower width or scroll within the table while keeping the category visible. Use **Sex** in the result heading where the prompt is available. | M |
| 4. **More → Save as…** → name and save the dashboard → **Open dashboard…** → select the saved file. | **Code:** **Save** writes to the current path, with the destination in a tooltip and confirmation in status. Dashboard accepts .pgm, .cvs7 and .map7. **Screen:** Opening the prepared .pgm displayed both cards and “Opened cholera-dashboard.pgm.” | Save as is one level down, and a .pgm can also be an Analysis program. Opening a program with no READ yields “this file has no READ, so it is not a dashboard” without a recovery step. | Show **Save dashboard as…** near **Open dashboard…**, display the active filename, and tell users to select a saved dashboard or use **Open data…** to start from a data file. | M |

## E. StatCalc · Four counts in a 2×2 table

Source: `apps/statcalc/src/lib.rs`, `two_by_two.rs`, `result_export.rs`.

| Step and first place to look | What happened | Problem | Suggested fix | Size |
| --- | --- | --- | --- | --- |
| 1. Left menu → **Analysis of summary data → Tables (2 x 2 x N)**. | **Screen:** The calculator heading repeats the menu label. The intro says results update as you type. | Someone looking for a single 2×2 must recognize “x N” and distinguish the table from sample-size and case-control choices. | Use **2×2 table** in the menu and keep additional strata as an action after the first table. | S |
| 2. Enter 46 and 29 in **Exposed +**, then 17 and 33 in **Exposed −**, under the respective **Outcome +** and **Outcome −** columns. | **Screen:** The built-in example uses those counts and shows total 125 and cross-product odds ratio 3.0791. **Code:** No calculation click is needed. **Clear** resets the table. Invalid values such as `17.5` produce “\"17.5\" is not a whole number of people.” | The result pane reports the bad value without pointing to the specific box. A preceding blank cell can delay detection. **Add stratum** competes with the basic task. | Mark the cell, say “Enter a whole count, 0 or more” beside it, and leave additional strata below the basic input workflow. | M |
| 3. Read **Measures of association** and **Statistical tests**. Look there for **Save as picture…** or **Print**. | **Screen:** Both buttons sit far right and high above the results they belong to, detached from the result headings and aligned with the input options. **Code:** The result toolbar right-aligns the actions. If the content pane falls below its two-column threshold, results stack below inputs, with the results table horizontally scrollable. | At 1366×768, a stacked layout or reduced height can put later tests below the fold. The exposed export controls can be missed or mistaken for actions on the entire calculator. | Place both actions next to a **Results** heading aligned with the measures table. Keep that heading and the actions together in both layouts. | S |

## F. Analysis · Open an Excel-style CSV

Source: `apps/analysis/src/lib.rs`, `dialogs.rs`.

| Step and first place to look | What happened | Problem | Suggested fix | Size |
| --- | --- | --- | --- | --- |
| 1. **Read data…** at top left → **Choose…** → select `excel-export.csv`. | **Screen:** The modal is titled **READ: open data** and offers Recent data sources, Choose, Look inside and Pick several files. **Code:** Program **Open…** has the hover “Open a program (.pgm)” and uses a program picker. | Opening a CSV from the Program row is a dead end for data import. **PGM** is explained only by the Program zone and hover. Extra source options occupy the same space as the common single-file path. | Rename the Program button **Open program…**. Put **Choose data file…** in the first row of a plain **Open data** dialog. De-emphasize multi-file and inspection tools. | S |
| 2. **Insert & Run** → look for the file name and record count. | **Screen:** The prepared program loaded 4 records and 3 variables. FREQ Sex showed two F and two M. **Code:** The file chooser checks the file automatically. The modal shows “To finish: choose a file” before a file is selected. | **Insert & Run** sounds like a script action. At shorter heights the editor and Output share the remaining space, while the essential proof of import is split between the title, Fields and Output. | Put **Load data** in the confirmation row and show “4 records · 3 fields” next to the loaded source, with the command details in the Program pane. | M |
| 3. Recover if the path or file type is wrong. Look first at the modal and then Output. | **Code:** The command runs in Output and can stop on an error. Before correcting the hand-written fixture, **Screen** showed “don't know how to read” for the directory token followed by supported suffixes. The final CSV capture uses the corrected full path. | Listing extensions helps identify format, but a directory or bad path calls for a concrete next step. The message doesn't return the user to the chooser. | For a directory, say “Choose a file inside this folder.” For an unreadable CSV, keep the chosen path and offer **Choose another file…** beside the error. | M |

## Top 10 by expected field-use frequency

Ranked by repeated exposure in routine field work first, then setup and recovery tasks. This is a walkthrough judgment, with no measured usage counts.

1. **M · Enter** Put save state and the next repair beside Save across pages.
2. **M · Analysis** Give Read data a **Load data** action and distinguish it from **Open program**.
3. **M · Analysis** Show questionnaire prompts alongside variable names in statistics pickers.
4. **M · Analysis** Link to result headings and let users collapse the Program pane.
5. ~~**M · Enter** Give impossible dates immediate, field-specific feedback on imported forms.~~ *Opus review: already done — `canvas.rs` `entry_error` draws the date warning on the page layer for placed forms (0b2a6696); not a gap.*
6. **S · Analysis** Lead Tables with risk factor and outcome. Fold away survey options.
7. **M · Dashboard** Make saved dashboard names and destinations visible and give reopen errors a recovery action.
8. **S · StatCalc** Place **Save as picture…** and **Print** beside the results heading.
9. **M · Dashboard** Expose **Epi curve** in Add card and label the edit action.
10. **M · Designer** Put **Add field** beside the page name and guide placement.
