# Chapter 13 command checklist

This checklist follows the printed chapter, including EXECUTE and REGRESS, which the web introduction omits from its Analysis table. Page numbers below use the guide’s numbering. “Works” means the stated operation runs. “Differs” means it runs, but not as in Epi Info 7. “Partial” names a working form and a limit. “Missing” means the command has no implementation for its documented purpose. The review covers command behavior in source and existing tests, not every option or guide example. [CDC user guide, chapter 13](https://stacks.cdc.gov/view/cdc/40256/cdc_40256_DS1.pdf) · [CDC command index](https://www.cdc.gov/epiinfo/user-guide/command-reference/introduction.html)

## Enter check code

The [check-code interpreter](../apps/enter/src/checkcode.rs) and its [tests](../apps/enter/src/checkcode/tests.rs) read the form’s saved commands. [Enter](../apps/enter/src/lib.rs) applies their effects during entry.

| Page | Command | Status | Behavior |
| --- | --- | --- | --- |
| 13-2 | ASSIGN | Works | Assigns expressions to fields and variables. Windows DLL calls are left out on purpose; the epidemic-week and unique-ID objects are built in. |
| 13-4 | AUTOSEARCH | Works | Searches matching fields, shows matching records and lets the user continue typing. |
| 13-6 | BEEP | Works | Plays the desktop alert if sound is available. |
| 13-7 | CLEAR | Works | Clears named fields or the questions in a group. |
| 13-9 | COMMENTS | Works | Skips text inside /* … */ comments. |
| 13-10 | DEFINE | Works | Defines variables in Enter check code: STANDARD resets on each new record, GLOBAL keeps its value across records and related forms for the session, and PERMANENT is read and written from the same permanent-variables.json as Analysis. `DEFINE name = expression` evaluates and stores the value. |
| 13-13 | DEFINE DLLOBJECT | Works | The guide’s epidemic-week and unique-ID objects map to built-in Rust functions. Other Windows DLL objects are left out on purpose and report their name. |
| 13-13 | AFTER / END-AFTER | Works | Runs the block after its entry event. Form After runs when you leave the form, after any save. Field changes in Form After are temporary. |
| 13-14 | BEFORE / END-BEFORE | Works | Runs the block before its entry event. |
| 13-15 | CLICK / END-CLICK | Works | Runs the field’s click block. |
| 13-16 | EXECUTE | Works | Opens documents and http/https/mailto links with the platform opener, and runs programs after a Yes/No approval — kept as a deliberate safety difference (Epi Info 7 runs with no confirmation). On Windows, .bat and .cmd run through cmd /C as programs, matching Epi Info 7's Enter rule. Quote paths and each argument separately; WAITFOREXIT waits for the launched process. |
| 13-18 | GOTO | Works | Moves to a field or a page by name or number; `GOTO +1` and `GOTO -1` move relative to the current page and stay put at the ends. `GOTO +2` moves two pages on; Epi Info 7 treats only +1 and -1 as relative and reads `+2` as page 2. |
| 13-20 | HIDE | Works | Hides fields or a group and its questions. Keeps their values. |
| 13-20 | UNHIDE | Works | Shows hidden fields or a group and its questions. |
| — | DISABLE / ENABLE | Works | Disables or enables fields or a group and its questions. |
| — | HIGHLIGHT / UNHIGHLIGHT | Works | Changes the named fields or group box only. |
| — | SET-REQUIRED / SET-NOT-REQUIRED | Works | Changes whether a field needs a value. Group names have no effect. |
| 13-22 | IF / THEN / ELSE | Works | Runs conditional blocks, including nested conditions. |
| 13-26 | NEWRECORD | Works | Requests a new record through Enter’s navigation logic. |
| — | DIALOG (check code) | Works | Shows messages, and asks for a value (text, number, yes/no, date or a choice from a list) into a field or DEFINEd variable; the rest of the block, also after an IF, runs once it is answered. Cancel leaves the value as it was. |
| — | QUIT (check code) | Works | Closes the form the way closing the window does: the record is checked and saved first, as Epi Info 7 closes only a record that can be closed. |
| — | GEOCODE | Left out on purpose | Turns an address into latitude and longitude through an online map service; this is an offline tool. Enter the coordinates, or pick them on the map. |

## Classic Analysis

The [parser](../crates/epi-analysis/src/program/parser.rs) reads commands. The [interpreter](../crates/epi-analysis/src/program/interp.rs) runs them. The [program tests](../crates/epi-analysis/tests/program.rs), [file and session tests](../crates/epi-analysis/tests/housekeeping.rs) and [table-combination tests](../crates/epi-analysis/tests/combine.rs) exercise commands through the program runner.

| Page | Command | Status | Behavior |
| --- | --- | --- | --- |
| 13-27 | ASSIGN | Works | Calculates values for selected rows. Windows DLL calls are left out on purpose; the epidemic-week and unique-ID objects are built in. |
| 13-30 | BEEP | Works | Plays the desktop alert if sound is available. |
| 13-31 | CANCEL SELECT / SORT | Works | Clears the selection or restores the original row order. |
| 13-32 | CLOSEOUT | Works | Stops writing to the current output file. |
| — | CMD / CALL | Works | CMD stores commands for the session. CALL runs them by name. Unknown names and recursive calls report errors. |
| 13-33 | COXPH | Works | Fits a Cox model; a time function (`AGE :LN(STIME):`, or Extended terms in the dialog) fits the extended Cox model. Epi Info 7 reads time functions but does not use them, so R `coxph(tt = )` is the check. |
| 13-35 | DEFINE | Works | Creates working variables with STANDARD (default, per current data), GLOBAL (one value across READs) and PERMANENT (kept in permanent-variables.json in the settings folder across sessions, shared with Enter; Epi Info 7 uses EpiInfo.Config.xml). `DEFINE name = expression` evaluates and stores the value. |
| 13-37 | DEFINE DLLOBJECT | Works | The guide’s epidemic-week and unique-ID objects map to built-in Rust functions. Other Windows DLL objects are left out on purpose and report their name. |
| 13-38 | DEFINE GROUPVAR | Works | Groups source fields for LIST, WRITE, FREQ, TABLES and MEANS. Nested groups expand once per field. |
| 13-39 | DELETE FILE / TABLES | Works | Deletes named files, wildcard matches with a fixed extension, session tables and SQLite/PostgreSQL tables, including a project form's data table, after the warning "DELETE TABLES will permanently remove <table> (N records) from <file>. A backup is saved first. Delete?" unless RUNSILENT. SQLite is backed up whole beside the file; PostgreSQL exports the table as a CSV in the settings backups/ folder, and the output names what was removed and the backup even with RUNSILENT. DELETE {file} still protects the open data source; DELETE TABLES does not, matching Epi Info 7 (Rule_Delete_Table_Long drops the named table with no open-source guard). Quote file paths. Opening the form later (Enter, or READ in Analysis) puts its data table back empty, as Epi Info 7's Enter does. |
| 13-40 | DELETE RECORDS | Works | Non-permanent DELETE marks the chosen records deleted (RECSTATUS = 0) on a writable SQLite/PostgreSQL project form; UNDELETE sets them back. PERMANENT asks first (unless RUNSILENT), saves a backup — the whole SQLite file beside it, or the rows about to go as CSVs in the settings backups/ folder for PostgreSQL — then removes the records and their related child records in one transaction. Plain SQLite tables delete by PERMANENT the same way; non-permanent on a table with no RECSTATUS stays session-only. Read-only sources (CSV, Excel, Access, .prj) stay session-only and say so: “Your file is not changed. To keep the result: Data > Write (Export).”. |
| 13-40 | DIALOG | Works | Displays messages and asks for values, choices and files. Masks are not used to format input, and DBVIEWS lists the project's forms rather than Epi Info's named views. |
| 13-46 | DISPLAY | Works | Lists variable details (DEFINE, FIELDVAR, LIST ids or bare ids) and the tables or forms of the current source or a named file, with name, type and field count. OUTTABLE saves the listing as a session table to READ; Epi Info 7 writes it into the open database instead (a neutral difference). |
| 13-48 | EXECUTE | Works | Opens documents and http/https/mailto links with the platform opener, and runs programs after a Yes/No approval — kept as a deliberate safety difference (Epi Info 7 runs with no confirmation). On Windows, .bat and .cmd run through cmd /C as programs, matching Epi Info 7's Enter rule. Quote paths and each argument separately; WAITFOREXIT waits for the launched process. |
| 13-49 | FREQ | Works | Counts named variables or all fields with optional EXCEPT exclusions, strata and weights. |
| 13-52 | GRAPH | Works | Draws charts, including epi curves, scatter, box and normal Q–Q plots. Q–Q plots can use `* GROUP` for panels. WEIGHTVAR counts each record by its weight. |
| 13-55 | IF / THEN / ELSE | Works | Runs the chosen branch. A condition with no data field (constants, GLOBAL/PERMANENT values, DIALOG answers, or functions of them) is evaluated once and any command may run inside; a condition that uses data fields is evaluated per record, where ASSIGN, DEFINE, RECODE and nested IF run only on the branch's records and other commands report a clear error (Epi Info 7 runs those once over the whole data set). |
| 13-58 | KMSURVIVAL | Works | Calculates and plots survival. OUTTABLE saves the life table (group, time, at risk, failures, censored, survival, standard error, confidence limits) as a session table to READ; Epi Info 7 reads OUTTABLE but does not save a table. |
| 13-59 | LIST | Works | Lists named fields or all visible fields; * EXCEPT drops named fields and GRIDTABLE is accepted as a display option. |
| 13-60 | LOGISTIC | Works | Fits ordinary and matched models; NOINTERCEPT fits without the constant (checked against R's glm). Without the constant, the first categorical term keeps every value, as R does. RESIDUALS plots unweighted model diagnostics. |
| 13-61 | MEANS | Works | Reports numeric summaries and Shapiro–Wilk W/p (R's `shapiro.test`, 3–5000 values) with an optional group, weight or STRATAVAR (one report per stratum). Grouped results include Tukey HSD pairwise differences, simultaneous 95% limits and adjusted p-values (R's `TukeyHSD(aov())`). OUTTABLE saves one row per variable, stratum and group (Obs, Total, Mean, Variance, StdDev, Minimum, P25, Median, P75, Maximum, Mode) as a session table to READ; Epi Info 7 saves its internal value/count table instead. |
| 13-63 | MERGE | Differs | Sieben changes the data in memory. Use WRITE to save it. Epi Info 7 changes the table on disk. |
| 13-65 | PRINTOUT | Works | Epi Info 7 prints directly on Windows; here the browser's Print dialog is used on every system. |
| 13-66 | QUIT | Works | Stops the program. Epi Info 7 also closes Analysis; here the window stays open so the results can still be read. |
| 13-67 | READ | Works | Opens CSV, Excel, SQLite, PostgreSQL, Access .mdb and .accdb, .prj project files and session tables. Server databases (SQL Server, MySQL, MongoDB), REDCap (read its CSV export) and Web Survey are left out on purpose. |
| 13-69 | RECODE | Works | Maps values and ranges to new values. |
| 13-72 | REGRESS | Works | Fits linear models and reports partial F-tests for categorical predictors (R's `anova(reduced, full)`). NOINTERCEPT fits without the constant (checked against R's lm). Without the constant, the first categorical term keeps every value, as R does. Unweighted one-predictor models include Spearman's rho with a seeded percentile bootstrap CI (2,000 resamples, seed 20261215). |
| 13-73 | RELATE | Works | Joins by key, including related forms. |
| 13-75 | ROUTEOUT | Works | Writes subsequent output to a file in replace or append mode. |
| 13-76 | RUNPGM | Works | Runs a program file. `RUNPGM "Name"` runs a program saved in the project READ and `RUNPGM {project}:Name` one saved in another project, reading the project's metaPrograms table (Access .mdb/.accdb, .prj and SQLite). The rebuild's own projects don't create metaPrograms, so programs are saved in Epi Info 7; reading them is enough. |
| 13-77 | SELECT | Works | Filters rows by an expression. |
| 13-79 | SET | Works | Sets record selection and output options. STATISTICS = NONE hides FREQ limits and TABLES statistics; MINIMAL, INTERMEDIATE and COMPLETE show the FREQ limits and add TABLES 2x2 detail in three tiers (minimal: OR, RR, MH chi-square and Fisher; intermediate: + RD and the chi-square tests; complete: + MLE OR and mid-p). MEANS is unchanged. Epi Info 7 stores the level but its current FREQ, TABLES and MEANS show the same output at every level; the tiers here follow its older Table.vb. The default stays COMPLETE (full output). |
| 13-81 | SORT | Works | Orders rows by one or more keys. |
| 13-82 | SUMMARIZE | Works | Builds a summary table, optionally by group. |
| 13-83 | TABLES | Works | Produces cross-tabulations, including weighted and stratified tables. Several exposures before the outcome give one table each. |
| 13-85 | TYPEOUT | Works | Prints text or a file’s contents; BOLD, ITALIC, UNDERLINE and TEXTFONT colour/size style the saved page, and the window shows the plain text. Unknown formatting words are noted rather than ignored. |
| 13-86 | UNDEFINE | Works | Removes defined variables and protects source fields. |
| 13-87 | UNDELETE | Works | Restores records marked deleted: on a writable project form it sets RECSTATUS back to 1; elsewhere it returns the session-marked records. |
| 13-88 | WRITE | Works | Writes CSV, Excel (.xlsx, one sheet; APPEND adds rows) and Epi7 database tables. Access (.mdb) output is left out on purpose: .mdb files are read, and new data is written as CSV, Excel or SQLite. |

Functions and operators are in the [chapter 14 checklist](chapter-14.md).
