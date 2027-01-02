# Analysis commands, explained

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or endorsed it.

This page explains what each Analysis command is for, in plain words, with
an example you can run. For the exact syntax and how each command differs
from Epi Info 7, see the [command reference](commands.html).

The examples use CDC's sample project `Sample.mdb`, which comes with
Epi Info 7 (in `Projects/Sample`). Its **Oswego** form is a real outbreak:
75 people at a church supper in Oswego, New York, in April 1940; 46 fell ill.
Every example on this page was run in Sieben and gives the result shown.

If you know R, the last column of each table names the nearest tidyverse
or base-R function.

## Before you start: what the brackets mean

Each command has a dialog: choose it from the menus above the output, fill it
in, and it writes the command for you. If you type commands yourself, the
[command reference](commands.html) shows a pattern for each, for example:

```
DEFINE <new_variable> NUMERIC
```

The parts in angle brackets are for you to replace, **brackets included**:

```
DEFINE AgeMonths NUMERIC
```

Square brackets are different. They belong around a variable name that has
spaces or symbols in it, and they stay: `[Age in years]`.

If one line has a mistake, Analysis runs none of the program and says which
line to fix. To try a few lines at a time, select them and press
**Run selection**.

## A whole analysis in nine lines

```
READ {Sample.mdb}:Oswego
FREQ ILL
TABLES VANILLA ILL
TABLES VANILLA ILL STRATAVAR=SEX
MEANS AGE ILL
GRAPH DATEONSET GRAPHTYPE="Epi Curve" INTERVAL="1 Hours"
DEFINE AgeGroup TEXTINPUT
RECODE AGE TO AgeGroup LOVALUE - 14 = "Child" 15 - HIVALUE = "Adult" END
TABLES AgeGroup ILL
```

That is the usual order of an outbreak investigation: open the data, count
the cases, test each exposure, check for confounding, describe the people
and draw the epidemic curve. In Oswego, 43 of 54 people who ate vanilla ice
cream fell ill, against 3 of 21 who did not: a risk ratio of 5.6.

The sections below take the commands one group at a time.

## 1. Open and look

| Command | What it does | Example | In R |
|---|---|---|---|
| **READ** | Opens a dataset: CSV, Excel, SQLite, an Epi Info project (.mdb, .accdb, .db). Every program starts here. After `:` comes the form, table or sheet. | `READ {Sample.mdb}:Oswego` | `read_csv()`, `read_excel()` |
| **LIST** | Shows the records as a table. `*` shows every variable; names show only those. | `LIST NAME AGE SEX ILL` | `View()`, `select()` |
| **DISPLAY** | Shows facts *about* the data: each variable's type, how many values it has and how many are missing. | `DISPLAY DBVARIABLES` | `str()`, `glimpse()` |

Run DISPLAY first on any new file. It tells you the exact variable names to
type and warns you about missing values before they surprise you.

## 2. Choose the records

| Command | What it does | Example | In R |
|---|---|---|---|
| **SELECT** | Keeps the records where a condition is true. Every command after it uses only those records. | `SELECT SEX = "Female"` | `filter()` |
| **CANCEL SELECT** | Brings all the records back. | `CANCEL SELECT` | undo the `filter()` |
| **SORT** | Puts the records in order. | `SORT AGE` | `arrange()` |
| **CANCEL SORT** | Returns to the original order. | `CANCEL SORT` | |
| **DELETE** | Marks records as deleted, for example impossible values. Later commands skip them. | `DELETE AGE < 0` | `filter(!(...))` |
| **UNDELETE** | Brings deleted records back. | `UNDELETE *` | |

SELECT takes a **condition**, not a list of variables: `SELECT AGE >= 15`,
`SELECT ILL = (+)`, `SELECT District = "North" AND AGE < 5`. Text values go
in quotes and must match the data exactly: in Oswego, SEX holds `"Female"`,
not `"F"`. `(+)` and `(-)` mean Yes and No.

SELECT is how you restrict an analysis to a subgroup, such as one district,
under-fives or cases only. It changes nothing in the file. DELETE marks
records as bad data; on files Sieben can only read, the mark lasts until you
close Analysis.

## 3. Make and change variables

| Command | What it does | Example | In R |
|---|---|---|---|
| **Change type** | Check values before making a new variable. | **Variables → Change type → Number** | `as.numeric()`, `as.character()`, `as.logical()`, `as.Date()`, `factor()` |
| **DEFINE** | Creates a new, empty variable. Give it a type: `NUMERIC`, `TEXTINPUT`, `YN` or `DATEFORMAT`. | `DEFINE AgeMonths NUMERIC` | a new column |
| **ASSIGN** | Fills a variable from a calculation. | `ASSIGN AgeMonths = AGE * 12` | `mutate()` |
| **RECODE** | Turns values into groups, such as ages into age bands. | see below | `cut()`, `case_when()` |
| **IF** | Runs commands only for the records that meet a condition. | see below | `if_else()` |
| **UNDEFINE** | Removes a variable you made. | `UNDEFINE AgeMonths` | `select(-x)` |
| **HIDE** | Leaves a variable out of `LIST *` and other `*` lists. The data stays. | `HIDE CODE_RW` | |
| **UNHIDE** | Shows hidden variables again. | `UNHIDE *` | |

The order is always **DEFINE first, then fill it**:

```
DEFINE AgeGroup TEXTINPUT
RECODE AGE TO AgeGroup
  LOVALUE - 14 = "Child"
  15 - HIVALUE = "Adult"
END
```

```
DEFINE Elderly YN
IF AGE >= 60 THEN
  ASSIGN Elderly = (+)
ELSE
  ASSIGN Elderly = (-)
END
```

`LOVALUE` and `HIVALUE` mean "the lowest" and "the highest" value in the
data. Variables made this way last until you READ another file. To keep
them, save the data with WRITE.

## 4. Combine datasets

| Command | What it does | Example | In R |
|---|---|---|---|
| **MERGE** | Copies values from another file into matching records, and adds records that have no match. Both files need a shared ID. | `MERGE {lab.csv} NAME::NAME` | `left_join()`, `rows_upsert()` |
| **RELATE** | Links another table to this one by an ID, without changing either file. Use it for one patient with many visits or lab tests. | `RELATE {lab.csv} NAME::NAME` | a join for the session |

`NAME::NAME` reads "the NAME here matches the NAME there". The two names can
differ: `ID::CaseID`.

### How to merge, step by step

1. **READ the main file first.** It is the one you keep; the other file
   is poured into it.
2. **Find the shared ID.** Both files need a column that names the same
   person or place the same way: a case number is best, a name is risky
   (spelling, capitals, spaces). Check both with DISPLAY DBVARIABLES.
3. **MERGE the other file**, with the ID columns joined by `::`
   (here first, there second) and, if you like, a mode:

| Mode | Records in both files | Records only in the other file | Use it for |
|---|---|---|---|
| *(none)* | updated from the other file | added | the usual case |
| `UPDATE` | updated | left out | lab results or corrections for cases you already have |
| `APPEND` | left as they are | added | a second batch of new cases, such as last week's line list |

4. **Read the MERGE line in the output.** It says how many records were
   updated and added, and how many records and variables you have now.
   "0 updated" means the IDs did not match.
5. **WRITE the result** if you want to keep it. MERGE changes the data in
   Analysis, not the files on disk.

```
READ {Sample.mdb}:Oswego
MERGE {lab.csv} NAME::CaseID UPDATE
FREQ Lab
WRITE REPLACE "Text" {oswego-with-lab.csv} *
```

Here `lab.csv` has a `CaseID` column holding the same names as Oswego's
`NAME`, and a `Lab` column that is new to Oswego. After the merge, `Lab`
is a new variable; records with no lab result have it missing.

New columns are added. Where both files have the same column, values from
the other file replace yours for the matching records. Where the ID needs
two columns (village and household number), join them with AND:
`MERGE {visits.csv} Village::Village AND HH::HH`.

### How many rows will a link give me?

Use `MERGE` to update records when the other file has at most one row per
ID. Use `RELATE` to see the results beside each patient without changing
either file. Count patients first. A patient with two tests appears twice
in the linked table. A patient with no test stays once with a missing result.
`MATCHING` leaves patients without a match out.

If a house number is unique only within a village, match both columns
with `RELATE {houses.csv} Village::Village AND House::House`.

Suppose the village list has a row per hamlet, but you need just the
village population for each patient. This example needs two files with
`VillageID`. The manual's practice files use village names instead.

```
READ {patients.csv}
RELATE {villages.csv} VillageID::VillageID ONCE FOUND=Covered
```

- `ONCE` links each patient row once. It leaves out fields that differ
  between rows for the same village. Check that the population really
  is the village total before using it.
- If you expect just one row per village, use `UNIQUE` instead. It stops
  if a key repeats in the other file.
- `FOUND=Covered` makes `Covered` Yes if the village was on the list
  and No otherwise.

Output lists unmatched keys from the patient file, most frequent first,
and keys from the other file that no patient has. When linking by village
name, look for the same place spelt two ways. Check the source, correct
the spelling with **Clean → Clean text** and link again.

## 5. Save and report

| Command | What it does | Example | In R |
|---|---|---|---|
| **WRITE** | Saves the records you have now, with your new variables, to CSV, Excel, SQLite or PostgreSQL. `REPLACE` overwrites; `APPEND` adds. | `WRITE REPLACE "Text" {oswego-clean.csv} NAME AGE SEX ILL AgeGroup` | `write_csv()` |
| **SUMMARIZE** | Collapses the records into one row per group, with counts, means or sums, and stores it as a new table. | `SUMMARIZE Cases::COUNT() AvgAge::AVG(AGE) TO BySex STRATAVAR=SEX` | `group_by() \|> summarise()` |
| **TYPEOUT** | Writes your own text into the output, such as a heading or a note. | `TYPEOUT "Oswego church supper, April 1940"` | `cat()` |
| **ROUTEOUT** | Also writes the results that follow to a web page you name. Use it in a program you run again and again; otherwise click **Save report…**. | `ROUTEOUT {report.html} REPLACE` | `sink()` |
| **CLOSEOUT** | Stops writing to that web page. | `CLOSEOUT` | `sink()` |
| **HEADER** | Sets the heading for the next piece of output. | `HEADER 1 "Oswego outbreak"` | |

SUMMARIZE turns a line list into a summary table: cases per district per
week, for example. Its result is a table you can READ, chart or WRITE.

## 6. Control the program

| Command | What it does | Example |
|---|---|---|
| **SET** | Changes how Analysis treats records and output: whether missing values count, whether percents show, how much detail FREQ and TABLES give. | `SET PERCENTS = ON MISSING = OFF` |
| **DIALOG** | Asks the person running the program for a value. | `DIALOG "Oldest age to include?" MAXAGE NUMERIC` |
| **RUNPGM** | Runs another saved program. | `RUNPGM {cleaning.pgm}` |
| **QUIT** | Stops the program here. | `QUIT` |

### DIALOG: ask a question while the program runs

DIALOG works only in the Analysis window, because someone has to answer.
Run from the command line (`epi run`), it stops with a message.

```
READ {Sample.mdb}:Oswego
DIALOG "Oldest age to include?" MAXAGE NUMERIC TITLETEXT="Filter"
SELECT AGE <= MAXAGE
FREQ ILL
```

When the program reaches DIALOG, a box opens in the middle of the window
with the title "Filter" and the question. Type a number and press **OK** or
Enter. The answer is stored in `MAXAGE`, and the program goes on.
**Cancel** stops the program there.

Other kinds of answer: `TEXTINPUT` for text, `YN` for a Yes/No box, `DATEFORMAT`
for a date. With no variable, `DIALOG "Cleaning done."` just shows a
message with an OK button. DIALOG makes one program serve many people:
each user picks the district or age limit without editing the code.

A useful pattern: keep the cleaning steps (DEFINE, RECODE, DELETE) in one
program and call it with RUNPGM at the top of each analysis program.

## 7. Describe and compare

| Command | What it does | Example | In R |
|---|---|---|---|
| **FREQ** | Counts the records for each value, with percents and 95% confidence limits. | `FREQ ILL` | `table()`, `janitor::tabyl()` |
| **TABLES** | Cross-tabulates an exposure (first) against an outcome (second). For a 2×2 table it gives the risk ratio, odds ratio, chi-square and Fisher exact test. | `TABLES VANILLA ILL` | `epitools::riskratio()` |
| **TABLES … STRATAVAR=** | The same table within each level of a third variable, plus a Mantel-Haenszel summary. Use it to check for confounding or effect modification. | `TABLES VANILLA ILL STRATAVAR=SEX` | `mantelhaen.test()` |
| **MEANS** | Mean, median and spread of a number, overall or by group, with Shapiro–Wilk normality, a t-test, ANOVA, Tukey HSD and Kruskal-Wallis. Add `CHECKS=ON` for Levene, Welch and Games–Howell. | `MEANS AGE ILL` | `summary()`, `shapiro.test()`, `aov()`, `TukeyHSD()` |
| **TABLE1** | Put a code in brackets to count each value. Use Recode to name the groups. | `TABLE1 Age (Education) BY Regimen` | `gtsummary::tbl_summary()` |
| **CORRELATE** | Shows whether numbers move together: Pearson for a straight line, Spearman for ranks, with p-values as in R. Two numbers also give a scatter plot. | `CORRELATE Age Weight` | `cor.test()` |
| **MATCH** | Analysis for matched case-control data: McNemar test and the matched odds ratio. | `MATCH Exposed Case MATCHVAR = Pair` | `mcnemar.test()` |

Put the exposure first and the outcome second in TABLES and MATCH.

In Oswego, `TABLES VANILLA ILL` gives a risk ratio of 5.57 (95% CI 1.94 to
16.03). Stratified by sex, the Mantel-Haenszel odds ratio is 37.6 against a
crude 23.5, and the Breslow-Day test (p = 0.37) shows no clear difference
between the sexes. Sex does not explain the vanilla ice cream effect.

## 8. Models

| Command | What it does | Example | In R |
|---|---|---|---|
| **LOGISTIC** | Logistic regression: the odds of a Yes/No outcome, adjusted for several exposures at once. | `LOGISTIC ILL = VANILLA AGE` | `glm(family = binomial)` |
| **LOGISTIC … MATCHVAR=** | Conditional logistic regression for matched sets. | `LOGISTIC Case = Exposed MATCHVAR=Pair` | `survival::clogit()` |
| **REGRESS** | Linear regression for a numeric outcome, with partial F-tests for categorical predictors. Add `CHECKS=ON` to check the model: R's six plots, tests of what it assumes, equal slopes, adjusted means and robust limits. | `REGRESS SystolicBlood = Birthweight AgeInDays` | `lm()`, `anova()` |
| **Group order** | RECODE with `ORDER=ON` keeps text groups in rule order. REF picks the group to compare with. | `REGRESS Score = (Region, REF="East")` | `factor()`, `relevel()` |
| **KMSURVIVAL** | Kaplan-Meier survival curves by group, with log-rank test. The number in brackets is the value that means "the event happened". | `KMSURVIVAL SURVTIME = TREATMENT * CENSORED (0)` | `survfit()`, `survdiff()` |
| **COXPH** | Cox proportional-hazards model: the hazard ratio, adjusted for other terms. | `COXPH SURVTIME = TREATMENT * CENSORED (0)` | `coxph()` |

The outcome goes on the left of `=`. In Oswego, vanilla ice cream keeps an
odds ratio of 22.5 after adjusting for age. REGRESS runs on the
BabyBloodPressure form; KMSURVIVAL and COXPH on LEUKEM2, where placebo
patients relapse 4.5 times as fast as those on 6-MP.

### Can I trust this comparison?

Tick **Check the assumptions** or add `CHECKS=ON`. Look at the plots first,
then at the tests. Output suggests what to use if an assumption looks wrong.
A large p-value does not prove that it holds.

**Comparing averages.** To compare weight across clinics, run
`MEANS Weight Clinic CHECKS=ON`. Check how much the weights vary within
each clinic before you read the t-test or ANOVA.

**Linear regression.** To allow for age, run
`REGRESS Weight = Age (Clinic) CHECKS=ON`. Look at the six plots for
patterns in the errors and for records that pull the fitted line towards
them. Check whether the slope for age is the same in each clinic before
you use the adjusted means. If the slopes differ, the difference between
clinics depends on the age you choose.

**Logistic regression.** For example, `LOGISTIC Ill = Age Clinic CHECKS=ON`.

For ordinary logistic regression, check that there are enough events and
that no predictor splits the outcomes perfectly. Look for curves, predictors
that overlap and records that pull the fit. The two plots show average errors
and how much each record matters. Hosmer–Lemeshow checks how well the
probabilities fit. The area under the ROC curve shows how well the model
tells the outcomes apart. These checks need a model without matching or weights.

**Cox regression.** For example, `COXPH Days = Age Arm * Event (1) CHECKS=ON`.

Look for a change in each effect over time. A small
p-value or a slope in the red line suggests a change. If the variable is
not the exposure, try `STRATAVAR`. To model a changing effect of age, keep
`Age` and add `Age :LN(Days):` when `Days` is the time variable. Run the
checks before adding time functions and without weights.

## 9. Graphs and maps

All graphs use GRAPH with a `GRAPHTYPE`. `*` adds a second variable to group by.

| Graph | Use it for | Example |
|---|---|---|
| **Epi curve** | Cases by date or time of onset: the shape shows a point source, a continuing source or person-to-person spread. | `GRAPH DATEONSET GRAPHTYPE="Epi Curve" INTERVAL="1 Hours"` |
| **Column** | Comparing counts across groups, upright bars. | `GRAPH SEX * ILL GRAPHTYPE="Column"` |
| **Bar** | The same, lying down; better for long labels. | `GRAPH SEX GRAPHTYPE="Bar"` |
| **Pie** | Shares of a whole, for a few categories. | `GRAPH SEX GRAPHTYPE="Pie"` |
| **Line** | A trend over an ordered variable. | `GRAPH AGE GRAPHTYPE="Line"` |
| **Box Plot** | The spread of a number: median, quartiles and outliers. | `GRAPH AGE GRAPHTYPE="Box Plot"` |
| **Normal Q-Q** | Sample quantiles against normal theoretical quantiles, with a quartile reference line. Add `* GROUP` for one panel per group. | `GRAPH AGE * SEX GRAPHTYPE="Normal Q-Q"` |
| **Scatter** | Two numbers against each other. | `GRAPH Birthweight SystolicBlood GRAPHTYPE="Scatter"` |
| **MAP (areas)** | Shades each district by a count or average. **Needs a boundary file** (see below). | `MAP COUNT(ID) District :: {districts.kml} : Name` |
| **MAP (points)** | Plots each record at its latitude and longitude. Needs no boundary file, only two number columns. | `MAP POINTS Latitude Longitude` |

In Oswego, 44 of the 46 cases fell ill between 21:00 on 18 April and 02:30
the next morning: one meal, one source. The case at 15:00, before the
supper began, is worth a closer look.

### Maps of areas need a boundary file

Your data says *which* district each case is in. It does not say what the
district looks like. For that, MAP needs a second file holding the outline
of every district: a **boundary file**. Sieben reads three kinds:

- **KML** (`.kml`), from Google Earth and many ministries of health.
- **GeoJSON** (`.geojson` or `.json`).
- **Shapefile** (`.shp`). A shapefile is several files with the same name;
  keep at least the `.shp` and its `.dbf` in the same folder.

Free boundaries for most countries come from
[geoBoundaries](https://www.geoboundaries.org) and
[GADM](https://gadm.org), at country, region and district level. The
humanitarian [HDX](https://data.humdata.org) site has the official ones
many health programmes use.

The boundary file has its own table, with a name or code for each area.
MAP joins your data to it, so one column in each must hold the same
values, spelled the same way:

```
MAP COUNT(ID) District :: {districts.kml} : Name
    ───────── ────────    ───────────────   ────
    what to   the area    the boundary      the area column
    shade by  column in   file              in the boundary
              your data                     file
```

Not sure what the boundary file's columns are called? Put any name after
the last `:` and run it. The error lists them: *the map's areas have no
attribute "Wrong" (they have: name, County_Name, County_Code)*.

A worked example with CDC's sample (`Projects/KML_Example` in Epi Info 7):
uninsured people per county in Maryland, joined by county code.

```
READ {ACS_11_1YR_HealthInsurance.xls}
MAP AVG(ESTIMATE) [GEO.id2] :: {Maryland_Counties.kml} : County_Code
```

The output lists each county with its value and says "16 of 24 areas
have data". The other eight are on the map but unshaded. If that number
is 0, the two columns do not match: check spelling, capitals and leading
zeros (`"01"` is not `1`).

A shapefile works the same way. You do not READ it: READ is for your data,
and MAP opens the boundary file itself. Name the `.shp`; its `.dbf` and
`.shx` must sit beside it. Teen births per state in Mexico, from CDC's
`Sample.mdb` and `MXState.shp`:

```
READ {Sample.mdb}:MexMap95
MAP AVG(PerTeenBirths95) STATE :: {MXState.shp} : NAME
```

"32 of 32 areas have data": every state name matched.

### Maps of points

`MAP POINTS` needs no boundary file, only latitude and longitude in
decimal degrees (`51.5133`, not `51° 30′ 48″`). John Snow's 1854 cholera
deaths in London (`Projects/JohnSnow` in Epi Info 7):

```
READ {JohnSnow.mdb}
MAP POINTS Latitude Longitude
```

Add `* Variable` to colour the points by group: `MAP POINTS Latitude Longitude * Deceased`.

### When you need more than the dashboard map

Click **Big map** on a dashboard map to work with it in detail. For a full
geographic information system, use QGIS or RustGIS (both free) and bring
the areas back as a `.geojson` file.

## Where to go next

- The [command reference](commands.html): every command and function, with
  the page in CDC's Epi Info 7 user guide and any difference in Sieben.
- CDC's [Epi Info 7 user guide](https://stacks.cdc.gov/view/cdc/40256),
  chapters 13 (commands) and 14 (functions).
