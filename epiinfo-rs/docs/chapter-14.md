# Chapter 14 checklist: functions and operators

This checklist follows chapter 14 of the Epi Info 7 user guide (Functions and Operators) and CDC's function rules in `cdc-epi-info-7/Epi.Core.EnterInterpreter/Rules/Functions` and `Epi.Core.Interpreter/Rules`. Epi Info Sieben is independent of CDC; Epi Info™ is CDC's trademark, used here only to say where the behaviour comes from. Analysis and Enter's check code share one expression evaluator, so each row holds for both unless the notes say otherwise. “Works” means the function runs and gives what CDC's rule computes on the tested cases ([tests](../crates/epi-analysis/tests/functions.rs)). Page numbers are the guide's.

| Page | Function or operator | Status | Notes |
|---|---|---|---|
| 14-5 | AND, OR, XOR, NOT | Works | A missing value in a comparison is false, as in Epi Info. |
| 14-6 | Arithmetic: `+ - * / ^ MOD %`, `&` (join text), date + days | Works | |
| 14-8 | Comparisons: `= <> < > <= >=` | Works | `x = (.)` tests for a missing value. |
| 14-10 | LIKE | Works | `*` any text, `?` one character, ignoring case. |
| 14-13 | ABS | Works | |
| 14-13 | DAY | Works | |
| 14-14 | DAYS | Works | Whole days between two dates. |
| 14-14 | EXISTS | Works | Yes if the file exists. |
| 14-15 | EXP | Works | |
| 14-16 | FILEDATE | Works | The file's last change, local time. |
| 14-16 | FINDTEXT | Works | 1-based position, ignoring case; 0 if not found. |
| 14-17 | FORMAT | Works | The guide's named formats (General Number, Currency, Fixed, Standard, Percent, Scientific, Yes/No, True/False, On/Off, General/Long/Medium/Short Date, Long/Medium/Short Time) and common patterns such as `"0.00"`, `"#,##0"`, `"0%"`, `"dd/MM/yyyy HH:mm"`. Differs: the “system” formats use one fixed style (e.g. Long Date = “March 1, 2024”), not the computer's regional settings. |
| 14-20 | HOUR | Works | Also MINUTE and SECOND, which CDC has but the guide does not list. |
| 14-21 | HOURS | Works | HOURS, MINUTES and SECONDS also subtract two clock times on the same day. |
| 14-21 | LN | Works | |
| 14-22 | LOG | Works | Base 10. |
| 14-23 | MINUTES | Works | |
| 14-23 | MONTH | Works | |
| 14-24 | MONTHS | Works | Completed months, as CDC's Rule_Months. |
| 14-24 | NUMTODATE | Works | |
| 14-25 | NUMTOTIME | Works | Gives the time as `HH:MM:SS` text (time-only fields are stored as text here). |
| 14-27 | RECORDCOUNT | Works | Analysis: records in the current data. Enter: records saved in the form. |
| 14-28 | RND | Works | `RND(max)` or `RND(min, max)`: a whole number, the maximum excluded, as .NET Random.Next. |
| 14-28 | ROUND | Works | Halves away from zero; `ROUND(x, decimals)` as CDC's two-value form. |
| 14-29 | SECONDS | Works | |
| 14-30 | SUBSTRING | Works | 1-based start; a length past the end stops at the end. |
| 14-31 | SYSTEMDATE | Works | |
| 14-32 | SYSTEMTIME | Works | |
| 14-32 | TRUNC | Works | |
| 14-33 | TXTTODATE | Works | ISO, numeric date text and dates with a month name, such as `Jul 4, 1976`. Differs: text that is not a date gives a missing value; Epi Info 7 returns the text unchanged. |
| 14-33 | TXTTONUM | Works | |
| 14-34 | UPPERCASE | Works | LOWERCASE, PROPERCASE, TRIM and REPLACE too. TRIM removes spaces at both ends and repeated spaces inside. |
| 14-35 | YEAR | Works | |
| 14-35 | YEARS | Works | Completed years. |

## In CDC's code but not in the guide

| Function | Status | Notes |
|---|---|---|
| COS, SIN, TAN, STEP, STRLEN, LINEBREAK, ENVIRON, CURRENTUSER | Works | CURRENTUSER is the login name (Epi Info 7 on Windows shows DOMAIN\user). |
| EPIWEEK, ZSCORE, PFROMZ, SQRT | Works | See chapter 13 for EPIWEEK and the AnthStat functions. |
| LAGVALUE, GROUPROWINDEX | Works | Analysis. The value in the previous record, and a count 1, 2, 3… that starts again when the value changes (e.g. visit number per patient after SORT). GROUPROWINDEX() with no variable numbers all the records; Epi Info 7 needs a variable. As CDC, ASSIGN walks the records forward in SORT order. LAGVALUE keeps the value's type; Epi Info 7 gives it as text. |
| POISSONLCL, POISSONUCL | Works | Analysis. Exact 95% limits for a count, as R's `poisson.test`; Epi Info 7 uses an approximate chi-square, so its last digits can differ. |
| ISUNIQUE | Works | Enter check code: Yes if no other saved record has the same values in the named fields (compared as AUTOSEARCH does). |
| SYSTEMLATITUDE, SYSTEMLONGITUDE, SYSTEMALTITUDE, SYSTEMBARCODE, GETCOORDINATES, SENDSMS | Left out on purpose | Phone features of the Android companion, which this desktop tool does not include. |

**Date differences and date parts.** CDC's code has DateDiff and DatePart, but only as the shared engine behind other functions; Epi Info 7 does not accept `DATEDIFF(...)` or `DATEPART(...)` in a program. Use `YEARS`, `MONTHS`, `DAYS`, `HOURS`, `MINUTES` or `SECONDS(date1, date2)` for a difference, and `YEAR`, `MONTH`, `DAY`, `HOUR`, `MINUTE` or `SECOND(date)` for a part. Programs written this way also run in Epi Info 7.
