# Coming from R

Use this table to find the Classic Analysis command for a task you do in R.

| Sieben | R | What it does |
| --- | --- | --- |
| **Read and combine data** | | |
| `READ` with `*` or `SOURCE=` | `dplyr::bind_rows()` / `purrr::map_dfr(.id = ...)` | Stack files without a key and optionally record the source filename. |
| `RELATE` | `dplyr::left_join()` / `dplyr::inner_join()` | Add lookup fields by key. Use `MATCHING` to keep only matches. |
| `RELATE … UNIQUE` | `dplyr::left_join(relationship = "many-to-one")` | Stop if any lookup key repeats, even a key that has no match. |
| `MERGE` | `dplyr::rows_upsert()` / `rows_update()` / `rows_insert()` | Update or add records by key. `APPEND` skips keys already present. |
| **View data** (a button, not a command) | `View()` | Opens the records in the browser to sort, filter and search. |
| **Clean and reshape data** | | |
| `CLEANNAMES` | `janitor::clean_names()` | Standardises the variable names and lists the changes. `STYLE=PASCAL` writes PatientLastName. |
| `READ {f.xlsx} HEADER=5` | `readxl::read_excel("f.xlsx", skip = 4)` | Headings in row 5; the rows above are left out. |
| `REMOVE EMPTY` | `janitor::remove_empty()` | Drops entirely missing records and variables. |
| `DUPLICATES` | `janitor::get_dupes()` | Lists groups of repeated records and their sizes. |
| `EXCELDATE(number)` | `janitor::excel_numeric_to_date()` | Converts a 1900-system Excel serial to a date. |
| `CLEANDATE x TO y` | `janitor::convert_to_date()` | Reads typed dates and Excel day numbers mixed in one column. `FIRSTYEAR=1927` reads 93 as 1993 and 26 as 2026. `BEFORE=` checks them beside a later date. |
| `CLEANTEXT x TO y` | `stringr::str_squish()` with `dplyr::recode()` | Gives each word one spelling and applies your corrections. |
| `DEFINE` + `ASSIGN` | `dplyr::mutate()` | Define a variable and fill it with a calculation. |
| **Variables → Change type** | `as.numeric()`, `as.character()`, `as.logical()`, `as.Date()`, `factor()` | Check values first. Date opens Clean dates. Groups opens Recode. |
| `RECODE` | `dplyr::case_when()` / `cut()` | Assign new values using rules or ranges. |
| `RECODE … ORDER=ON` and `(Region, REF="East")` | `factor()` and `relevel()` | Keep text groups in rule order and pick the comparison group. |
| `SELECT` | `dplyr::filter()` | Use only records that meet a condition. |
| `SORT` | `dplyr::arrange()` | Set the record order. |
| `KEEP` / `DROP` | `dplyr::select()` | Keep or remove variables from the working data. |
| `RENAME` | `dplyr::rename()` | Change a variable name in the working data. |
| `RESHAPE LONG` / `RESHAPE WIDE` | `tidyr::pivot_longer()` / `tidyr::pivot_wider()` | Move repeat measurements between rows and columns. |
| `ROUND()` | `janitor::round_half_up()` | Round numbers to a chosen number of decimal places. |
| **Work with text** | | |
| `REPLACE(x, "a", "b")` | `stringr::str_replace_all(x, fixed("a"), "b")` | Changes every "a" in the text. |
| `TRIM()` | `stringr::str_squish()` | Remove spaces at both ends and repeated spaces inside. |
| **Work with dates** | | |
| `DMY()` / `MDY()` / `YMD()` | `lubridate::dmy()` / `mdy()` / `ymd()` | Read dates in a fixed order regardless of the display setting. |
| `SYSTEMDATE` / `NUMTODATE()` | `Sys.Date()` / `lubridate::make_date()` | Get today's date or build one from year, month and day. |
| `FLOORDATE()` | `lubridate::floor_date()` | Find the start of a week, month, quarter or year. |
| `ADDMONTHS()` | `lubridate`'s `%m+%` with `months()` | Add months and use the last day if the target month is shorter. |
| `WEEKDAY()` / `QUARTER()` | `lubridate::wday()` / `quarter()` | Get the weekday number (Sunday is 1) or calendar quarter. |
| `YEAR()` / `MONTH()` / `DAY()` | `lubridate::year()` / `month()` / `day()` | Get one part of a date. |
| `EPIWEEK()` | `lubridate::epiweek()` | Find the epidemiological week. |
| `DAYS()` / `MONTHS()` / `YEARS()` | `lubridate::interval()` with `%/%` | Count whole units between two dates. |
| Date `+ 7` | `Date + 7` | Move a date forward by seven days. |
| `FORMAT()` | `format()` | Display a date as text using a pattern such as `dd mmm yyyy`. |
| **Summarise and model** | | |
| `SUMMARIZE` | `dplyr::group_by()` then `summarise()` | Write counts or other summaries to a table. |
| `FREQ` | `dplyr::count()` / `table()` | Count records by value and show percentages. |
| `TABLES` | `table()` with `chisq.test()` / `epitools` | Cross-tabulate variables and show tests or risk estimates. |
| `MEANS` | `dplyr::group_by()` then `summarise(mean(...))`, `t.test()` or `aov()` | Summarise numeric values and compare group means. |
| `CORRELATE` | `cor.test()` | Compare each pair of numbers with Pearson and Spearman. |
| `DESCRIBE` | `skimr::skim()` | Inspect variables and count missing values. |
| `TABLE1` | `gtsummary::tbl_summary()` | Build a summary table overall and by group. |
| `REGRESS` | `lm()` | Fit a linear regression. |
| `LOGISTIC` | `glm(..., family = binomial)` | Model the odds of a binary outcome. |
| `LOGISTIC … CHECKS=ON` | `car::residualPlots()`, `car::vif()`, `hatvalues()`, `cooks.distance()`, `pROC::auc()` | Check an unmatched, unweighted model, including Hosmer–Lemeshow with up to ten groups. |
| `KMSURVIVAL` | `survival::survfit()` | Estimate Kaplan–Meier survival curves. |
| `COXPH` | `survival::coxph(..., ties = "breslow")` | Fit a Cox proportional hazards model. |
| `COXPH … CHECKS=ON` | `survival::cox.zph()`, `car::vif()`, `residuals(fit, type = "dfbetas")` | Check the model and plot scaled Schoenfeld residuals. Strata are allowed, weights and time functions are not. |
| **Plot and map** | | |
| `GRAPH` | `ggplot2` | Plot data, for example as an epidemic curve or box plot. |
| `MAP … HOTSPOTS` | `spdep::localG()` | Look for clusters of high and low values in nearby areas. |
| `MAP … SMOOTH` | `spdep::EBest()` | Smooth area rates using global empirical Bayes estimates. |

**ROUND.** Sieben and Epi Info 7 round halves away from zero, so
`ROUND(2.5)` gives 3 and `ROUND(-2.5)` gives −3. Base R rounds halves to
even, so `round(2.5)` gives 2. `janitor::round_half_up()` uses the same
midpoint rule as Sieben.

## Joining two files (Excel XLOOKUP, SQL JOIN)

Suppose `patients.csv` has a `VillageID` for each patient and
`villages.csv` has one record per village with its name. To add the
village name to the patient data, run the following.

```text
READ {patients.csv}
RELATE {villages.csv} VillageID::VillageID
```

Each patient stays in the data. When the village ID has no match, the
village name is missing and Analysis reports the unmatched ID. If both
files have a field named `Site`, the patient field stays `Site` and the
lookup field becomes `villages.Site`.

| If you use | In Sieben |
| --- | --- |
| Excel `XLOOKUP` or SQL `LEFT JOIN` | `RELATE` keeps all current records and adds lookup fields. |
| SQL `INNER JOIN` | `RELATE … MATCHING` keeps only matched records. |
| SQL `FULL JOIN` or a keyed update that also inserts new records | `MERGE` with no mode updates matches and adds unmatched records. Use `MERGE … UPDATE` to update matches only. |
| SQL `UNION` by key | `MERGE … APPEND` adds records whose keys are absent from the current data. To stack every row like `UNION ALL`, use `READ` with a file list or pattern. |

Use `RELATE` for a lookup list. A plain `MERGE` would add the list's
unmatched rows as records. The lookup can be a CSV, an Excel sheet
(`{f.xlsx}:Sheet1`) or a project table. Run another `RELATE` to add
fields from a second lookup. The source files stay unchanged.

A repeated ID in the lookup list repeats each matching patient record.
Add `UNIQUE` to stop if a lookup key repeats.
