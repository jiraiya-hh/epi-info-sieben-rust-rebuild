# The Epi Info language

How to read it, write it, and think in it.

You can do all your work in Sieben by clicking. But each window writes a
command, and the commands make a program. If you can read the program, you can
check your work, repeat it next month, and send it to someone else.

The language is Epi Info 7's, with additions. A **+** marks what Sieben added:
Epi Info 7 does not know it. For the clicks, see the [manual](manual.md). For
every option, see the [command reference](commands.html).

**On this page:** [How a program runs](#1-how-a-program-runs) ·
[Read a command](#2-read-a-command) · [Signs](#3-the-signs) ·
[Values](#4-the-kinds-of-values) · [Logic](#5-logic) ·
[Make variables](#6-make-variables) · [Functions](#7-functions) ·
[All commands](#8-all-the-commands) · [A whole program](#9-a-whole-program) ·
[Send a program to Epi Info 7](#10-send-a-program-to-epi-info-7) ·
[When it goes wrong](#11-when-it-goes-wrong)

The examples use six made-up people, in [people.csv](manual/people.csv):

| ID | Age | Sex | Town | Ill | Onset | Visit |
|---|---|---|---|---|---|---|
| 1 | 10 | M | North Hill | Yes | 2 March 2026 | 4 March 2026 |
| 2 | 40 | F | North Hill | Yes | 3 March 2026 | 8 March 2026 |
| 3 | 70 | M | South Bay | No | | |
| 4 | | F | South Bay | Yes | 5 March 2026 | 6 March 2026 |
| 5 | 30 | M | north hill | | | |
| 6 | 65 | F | | No | | |

Look at the gaps. Person 4 has no age, person 5 does not say whether they were
ill, and person 6 has no town. Real data has gaps too, and most mistakes in
logic begin there.

## 1. How a program runs

![One table is open; each command changes it or reports on it](pictures/program.svg)

A program is a list of orders. Sieben follows them from top to bottom.

**One table is open at a time.** `READ` opens it. Every command after that
works on it, so you never name the data again.

Some commands **change** the open table: `SELECT`, `DEFINE`, `ASSIGN`. Others
**report** on it and leave it alone: `LIST`, `FREQ`, `TABLES`.

```epi
READ {people.csv}
SELECT Sex = "F"
FREQ Ill
```

Order matters. Here `FREQ` counts the three women, because `SELECT` came first.

Your CSV or Excel file stays as it was. To keep a changed table, `WRITE` it to
a new file.

## 2. Read a command

![A command: what to do, to which variables, and how](pictures/command.svg)

Most commands have the same three parts:

1. **What to do.** The first word.
2. **To which variables.** For a table: the exposure first, then the outcome.
3. **How.** The options, last. Each is `NAME=value`.

Models put the outcome first. Read `=` as "is explained by":

```
LOGISTIC Ill = Vanilla Age
```

Survival adds who had the event. The number in brackets is the code for yes:

```
KMSURVIVAL Days = Arm * Event (1)
```

Here `Days` is the time. Compare the groups in `Arm`. The curve counts an
event when `Event` is 1.

Write one command on a line. Capitals do not matter in commands or in the
names of variables: `freq ill` is `FREQ Ill`.

## 3. The signs

| Sign | Use it for | Example |
|---|---|---|
| `{ }` | a file | `READ {people.csv}` |
| `" "` | a text | `SELECT Town = "South Bay"` |
| `[ ]` | a name with a space or a sign in it | `FREQ [Blood group]` |
| `( )` | what to work out first | `SELECT (Age < 15 OR Age > 60) AND Ill = (+)` |
| `( )` around a code | count groups in Table 1 or compare groups in a model | `REGRESS Weight = (Clinic)` |
| `(+)` `(-)` `(.)` | yes, no, missing | `SELECT Ill = (+)` |
| `*` alone | everything | `LIST *` |
| `*` between two | in a graph: by; in a model: do they act together? | `GRAPH Onset * Sex` or `REGRESS Weight = Age Sex Age*Sex` |
| `*` in a text after `LIKE` | any letters, or none | `SELECT Town LIKE "North*"` |
| `*` first on a line | a note; it does not run | `* Women only` |
| `NAME=value` | an option at the end | `TABLES Milk Ill STRATAVAR=Sex` |
| `END` | finish an `IF` or a `RECODE` | |

A space ends a name. If a heading in your file is `Blood group`, `FREQ Blood
group` asks for two variables, and Sieben finds neither. Write `[Blood group]`.
To be rid of the brackets, change the name once:
`RENAME [Blood group] TO BloodGroup`.

## 4. The kinds of values

| Kind | In `DEFINE` | You write | Such as |
|---|---|---|---|
| Number | `NUMERIC` | digits, with a point | `37.5` |
| Text | `TEXTINPUT` | in quotes | `"North Hill"` |
| Yes/No | `YN` | a sign in brackets | `(+)` or `(-)` |
| Date | `DATEFORMAT` | a function reads it safely | `YMD("2026-03-05")` **+** |
| Missing | any kind | a point in brackets | `(.)` |

The kind decides what you may do. You can take the mean of a number, not of a
text. If a column of numbers came in as text, change it with **Variables →
Change type**.

**Yes/No is not text.** For a Yes/No variable write `Ill = (+)`. If you write
`Ill = "Yes"`, no record matches, and Sieben says so in a note.

**Dates have an order problem.** `04/03/2026` is 4 March to one reader and
April 3 to another. `YMD`, `DMY` and `MDY` say which.

## 5. Logic

A condition is a question with the answer yes or no. Sieben asks it of each
record in turn.

### Compare

| Sign | Asks |
|---|---|
| `=` | is it the same? |
| `<>` | is it different? |
| `<` `<=` | is it less? less or the same? |
| `>` `>=` | is it more? more or the same? |
| `LIKE` | does the text fit the pattern? |

`>` leaves out the number itself and `>=` keeps it. `Age > 15` drops the
15-year-olds.

### Join: AND, OR, NOT

![Six people: who is kept by each condition](pictures/logic.svg)

- **AND** keeps those who pass both. It makes the group **smaller**.
- **OR** keeps those who pass one, or both. It makes the group **bigger**.
- **NOT** turns the answer round.

In speech we say "the women **and** the men". In logic that is `OR`: no one
person is both.

| Condition | Keeps ID |
|---|---|
| `SELECT Sex = "F"` | 2, 4, 6 |
| `SELECT Age > 30` | 2, 3, 6 |
| `SELECT Sex = "F" AND Age > 30` | 2, 6 |
| `SELECT Sex = "F" OR Age > 30` | 2, 3, 4, 6 |
| `SELECT NOT Sex = "F"` | 1, 3, 5 |
| `SELECT Sex = "F" XOR Age > 30` | 3, 4 |

`XOR` is rare: one or the other, but not both.

### Brackets first

Sieben works out what is in brackets, then `NOT`, then `AND`, then `OR`. So
these two differ:

| Condition | Read it as | Keeps ID |
|---|---|---|
| `SELECT Sex = "F" OR Sex = "M" AND Age > 60` | all women, and men over 60 | 2, 3, 4, 6 |
| `SELECT (Sex = "F" OR Sex = "M") AND Age > 60` | anyone over 60 | 3, 6 |

When you mix `AND` with `OR`, use brackets. They cost nothing, and the next
reader will not have to guess.

### Missing values

This is where careful people go wrong. A missing age is not over 30. It is not
under 60 either. It fails both questions:

| Condition | Keeps ID | Person 4, no age |
|---|---|---|
| `SELECT Age > 30` | 2, 3, 6 | out |
| `SELECT Age < 60` | 1, 2, 5 | out |
| `SELECT NOT Age > 30` | 1, 4, 5 | **in** |
| `SELECT Age <> 40` | 1, 3, 4, 5, 6 | **in** |

So `NOT Age > 30` is not the same as `Age <= 30`. The first keeps the people
whose age you do not know.

Two rules keep you safe. Say what you want, not what you do not want. And look
for the gaps before you begin:

| Condition | Keeps ID |
|---|---|
| `SELECT Age = (.)` | 4 |
| `SELECT Age <> (.)` | 1, 2, 3, 5, 6 |
| `SELECT Ill = (-)` | 3, 6 |
| `SELECT Ill <> (+)` | 3, 5, 6 |

The last two differ by person 5, who gave no answer.

### Four traps

**A range needs the name twice.**

| Condition | Keeps ID | |
|---|---|---|
| `SELECT Age >= 10 AND Age <= 40` | 1, 2, 5 | right |

`10 <= Age <= 40` is how we write it on paper. Sieben stops with an error.

**So does a list.**

| Condition | Keeps ID | |
|---|---|---|
| `SELECT Age = 10 OR Age = 40` | 1, 2 | right |
| `SELECT Age = 10 OR 40` | 1, 2, 3, 4, 5, 6 | wrong: a note, not an error |

In the second line `40` stands alone. It is not zero, so it counts as yes, for
everyone. Sieben runs the line as written, but asks: `Did you mean Age = 40?`

**`=` wants the whole text; `LIKE` wants a part.** Capitals do not matter to
either.

| Condition | Keeps ID |
|---|---|
| `SELECT Town = "North Hill"` | 1, 2, 5 |
| `SELECT Town = "North"` | none |
| `SELECT Town LIKE "North*"` | 1, 2, 5 |
| `SELECT Town LIKE "*Bay"` | 3, 4 |

For more, see [LIKE](#find-a-word-inside-a-text-like).

**One `SELECT` adds to the last.**

![Each SELECT narrows the one before; SELECT alone brings everyone back](pictures/select.svg)

```epi
SELECT Sex = "F"
SELECT Age > 50
SELECT
```

The first keeps three people. The second keeps one of those three. `SELECT`
alone brings all six back. Read the line in the output after each one: it says
how many records are left.

### Find a word inside a text: LIKE

People in one town have Legionnaires' disease, a pneumonia caught by breathing
in fine drops of water. Where does it come from? The team took eight water
samples. The laboratory typed each result as a sentence. This outbreak is
invented; the file is [water.csv](manual/water.csv).

| Sample | Place | Result |
|---|---|---|
| W1 | Hotel cooling tower | Legionella pneumophila serogroup 1 |
| W2 | Hotel shower 204 | Legionella pneumophila serogroup 1 |
| W3 | Hotel shower 310 | Legionella pneumophila serogroup 10 |
| W4 | Hotel pool | No Legionella found |
| W5 | Market fountain | No Legionella found |
| W6 | Market cooling tower | Legionella anisa |
| W7 | Town hall tap | |
| W10 | School shower | No Legionella found |

`=` wants the whole text. `LIKE` is content with a part. Put a `*` where any
other letters may stand, and a `?` for exactly one.

| Write | It finds | Samples |
|---|---|---|
| `Result LIKE "Legionella*"` | starts with Legionella | W1, W2, W3, W6 |
| `Result LIKE "*serogroup 1"` | ends with serogroup 1, so not 10 | W1, W2 |
| `Place LIKE "*tower*"` | has tower anywhere | W1, W6 |
| `Sample LIKE "W?"` | W and one more letter or digit, so not W10 | W1, W2, W3, W4, W5, W6, W7 |
| `Result LIKE "*Legionella*"` | has Legionella anywhere | W1, W2, W3, W4, W5, W6, W10 |

Look at the last line. It also finds "**No** Legionella found". Read what your
pattern caught before you count it.

Capitals do not matter: `"legionella*"` finds the same four. The sign is `*`,
not the `%` of SQL.

Use `LIKE` wherever a condition stands. To keep some records:

```epi
READ {water.csv}
SELECT Result LIKE "Legionella*"
LIST Sample Place Result
```

To make groups from the words in a text:

```epi
READ {water.csv}
DEFINE Site TEXTINPUT
IF Place LIKE "Hotel*" THEN
  ASSIGN Site = "Hotel"
ELSE
  ASSIGN Site = "Elsewhere"
END
FREQ Site
```

To make a Yes/No variable:

```epi
READ {water.csv}
DEFINE Found YN
IF Result <> (.) THEN
  ASSIGN Found = Result LIKE "Legionella*"
END
FREQ Found
```

Four of seven have Legionella. Why seven? The result of W7 has not come back.
An empty text is not like anything, so without the `IF` it would count as No.
A test that is not finished is not a negative test.

## 6. Make variables

First `DEFINE` a variable, then fill it. `DEFINE` gives the name and the kind.

### ASSIGN: calculate

```epi
DEFINE AgeMonths NUMERIC
ASSIGN AgeMonths = Age * 12
```

`+ - * /` do what you expect, and `^` is "to the power of". `*` and `/` come
before `+` and `-`. `MOD` and `%` give the remainder at the same level as `*` and `/`.
`&` joins texts. If one part is missing, the answer to a sum is missing.

A condition has the answer yes or no, so it can fill a Yes/No variable:

```epi
DEFINE FromNorth YN
ASSIGN FromNorth = Town LIKE "North*"
```

Person 6 has no town, and gets No. If that is not what you want, use `IF`.

### IF: decide

![IF asks once; yes goes to THEN, no and missing go to ELSE](pictures/if.svg)

```epi
DEFINE AgeGroup TEXTINPUT
IF Age >= 15 THEN
  ASSIGN AgeGroup = "Adult"
ELSE
  ASSIGN AgeGroup = "Child"
END
```

Person 4 has no age, so they fail the question and become a **child**. Ask
about the gap first:

```epi
DEFINE AgeGroup TEXTINPUT
IF Age <> (.) THEN
  IF Age >= 15 THEN
    ASSIGN AgeGroup = "Adult"
  ELSE
    ASSIGN AgeGroup = "Child"
  END
END
```

Now person 4 stays missing. Each `IF` needs its own `END`. The spaces at the
start of a line are for you: they show what belongs inside.

### RECODE: make groups

![RECODE cuts the ages into groups](pictures/recode.svg)

For more than two groups, `RECODE` is shorter than `IF`:

```epi
RECODE Age TO AgeBand
  LOVALUE - 14 = "Child"
  15 - 59 = "Adult"
  60 - HIVALUE = "Older"
END
```

`LOVALUE` is the lowest value there is, and `HIVALUE` the highest. A missing
age stays missing.

Leave no hole between the groups. An age of 14.5 is in neither of the first
two, and becomes missing. If you have such ages, take off the part after the
point first, with `TRUNC(Age)`.

| You want | Use |
|---|---|
| a sum, a difference, a joined text | `ASSIGN` |
| two groups, or a condition on several variables | `IF` |
| three groups or more from one variable | `RECODE` |

## 7. Functions

A function takes what is in the brackets and gives one value back. Use it
wherever a value may stand.

```epi
DEFINE Delay NUMERIC
ASSIGN Delay = DAYS(Onset, Visit)
MEANS Delay
```

`DAYS(Onset, Visit)` counts from the first date to the second.

| For | Function | Gives |
|---|---|---|
| **Time between two dates** | `DAYS` `MONTHS` `YEARS` `HOURS` `MINUTES` `SECONDS` | `DAYS(Onset, Visit)`: whole days |
| **Time between two clock times** | `HOURS` `MINUTES` `SECONDS` | `MINUTES("08:15", "10:45:30")` gives 150.5 |
| **Part of a date** | `DAY` `MONTH` `YEAR` `HOUR`, `WEEKDAY` **+** `QUARTER` **+** | `MONTH(Onset)`: 1 to 12 |
| **Week of the epidemic** | `EPIWEEK` | `EPIWEEK(Onset)` |
| **Move a date** | `Onset + 7`, `ADDMONTHS` **+** | `ADDMONTHS(Onset, 1)`: a month later |
| **First day of the week or month** | `FLOORDATE` **+** | `FLOORDATE(Onset, "month")` |
| **Text to a date** | `YMD` `DMY` `MDY` **+**, `TXTTODATE` | `DMY("05/03/2026")` gives 5 March 2026. `TXTTODATE("Jul 4, 1976")` reads the month name. |
| **Today** | `SYSTEMDATE` | |
| **Round** | `ROUND` `TRUNC` | `ROUND(37.46, 1)`: 37.5; `TRUNC(37.9)`: 37 |
| **Mathematics** | `ABS` `EXP` `LN` `LOG` `SQRT` | `LN` is the natural log, `LOG` to base 10 |
| **Text to a number** | `TXTTONUM` | `TXTTONUM("12.5")`: 12.5 |
| **Tidy a text** | `UPPERCASE`, `TRIM` **+** `PROPERCASE` **+** `REPLACE` **+** | `PROPERCASE("north hill")`: North Hill |
| **Part of a text** | `SUBSTRING` | `SUBSTRING("North Hill", 1, 5)`: North |
| **Find in a text** | `FINDTEXT` | `FINDTEXT("Hill", Town)`: where it starts, 0 if absent |
| **Number to a text** | `FORMAT` | `FORMAT(37.5, "0.00")`: 37.50 |
| **The row before** | `LAGVALUE` | `LAGVALUE(Visit)` |

## 8. All the commands

Words in CAPITALS are the language. The rest are yours to change. `…` stands
for lines left out here; sections 5 and 6 show them whole.

### Open, join and save

| Write | It does |
|---|---|
| `READ {file.csv}` | opens a file: CSV, Excel, Access or a project |
| `READ {project.db}:Form` | opens one form of a project |
| `RELATE {lab.csv} ID::CaseID` | adds the **columns** of another table, where the keys match |
| `MERGE {more.csv} ID::ID` | adds or updates **records** in memory. Use WRITE to save the result. |
| `READ {clinic_*.csv} SOURCE=Clinic` **+** | puts the files of several places under one another |
| `WRITE REPLACE "Text" {out.csv} *` | saves the open table as a new file |
| `DELETE Age < 0` · `UNDELETE *` | marks records as deleted; takes the marks away |
| `RESHAPE LONG Jan Feb TO Month Cases ID=Clinic` **+** | turns columns into rows |
| `RESHAPE WIDE Cases BY Month ID=Clinic` **+** | turns rows into columns |

### Choose and order records

| Write | It does |
|---|---|
| `SELECT Age >= 15` | keeps the records that pass |
| `SELECT` | brings them all back |
| `SORT Age` · `CANCEL SORT` | orders the records; puts them back |
| `IF … THEN … ELSE … END` | runs commands only where the condition is true |

### Make and arrange variables

| Write | It does |
|---|---|
| `DISPLAY DBVARIABLES` | lists the variables and their kinds |
| `DEFINE Adult YN` · `UNDEFINE Adult` | makes a variable; takes it away |
| `ASSIGN Adult = Age >= 15` | fills it |
| `RECODE Age TO AgeBand … END` | makes groups |
| `RENAME FeverTemp TO Fever` **+** | gives a new name |
| `KEEP ID Age Sex` · `DROP Phone` **+** | keeps only these; removes these |

### Clean

| Write | It does |
|---|---|
| `CLEANNAMES` **+** | writes all the names of variables one way |
| `CLEANTEXT Sex TO SexClean … END` **+** | gives each word one spelling |
| `CLEANDATE Onset TO OnsetDate` **+** | reads typed dates |
| `CLEANAGE AgeText TO AgeYears` **+** | reads ages such as "8 months" |
| `DUPLICATES PatientID` **+** | lists records that repeat |
| `REMOVE EMPTY` **+** | removes empty rows and columns |

### Count and compare

| Write | It answers |
|---|---|
| `LIST *` | what is in the records? |
| `FREQ Ill` | how many of each? |
| `DESCRIBE *` **+** | what is in each variable, and what is missing? |
| `TABLE1 Age Sex BY Ill` **+** | who are these people, group by group? |
| `TABLES Vanilla Ill` | does the illness go with the exposure? |
| `TABLES Vanilla Ill STRATAVAR=Sex` | is it still so within each sex? |
| `TABLES Ate Ill WEIGHTVAR=Count` | the same, when each row stands for many people |
| `MATCH Milk Ill MATCHVAR=Pair` | the same, for matched cases and controls |
| `MEANS Age Ill` | does the average differ between groups? |
| `TTEST Before After` **+** | did the same people change? |
| `CORRELATE Age Weight` **+** | do two numbers move together? |

### When a number is a code

If 1 means Drug A, an average of treatment codes tells you nothing.
`TABLE1 (Regimen)` counts each code. Give the codes names with
**Variables → Recode**. In `RECODE`, `ORDER=ON` **+** keeps text groups
in the order of your rules.

In a model, put a group variable in brackets. To compare each region
with East, choose **Compare with** and pick East. The option is `REF=` **+**.

```
REGRESS Score = (Region, REF="East")
```

### Models

| Write | It answers |
|---|---|
| `REGRESS Weight = Age Sex` | what explains a number? |
| `LOGISTIC Ill = Vanilla Age` | what explains a yes or no? |
| `KMSURVIVAL Days = Arm * Event (1)` | how long until it happens, group by group? |
| `COXPH Days = Age Arm * Event (1)` | what makes it happen sooner? |
| `COXPH Days = Age Arm * Event (1) CHECKS=ON` **+** | Add `CHECKS=ON` to a model or a comparison to see what it assumes. |

### Graphs and maps

| Write | It draws |
|---|---|
| `GRAPH Onset GRAPHTYPE="Epi Curve" INTERVAL="1 Days"` | cases by day |
| `GRAPH Sex GRAPHTYPE="Column"` | also `"Bar"`, `"Line"`, `"Pie"`, `"Box Plot"` **+** |
| `GRAPH Age Weight GRAPHTYPE="Scatter"` | one dot for each person |
| `MAP POINTS Latitude Longitude` | each record on a map |

### The report and the program

| Write | It does |
|---|---|
| `HEADER 1 "Title"` · `TYPEOUT "Text"` | a title; a sentence of your own |
| `ROUTEOUT {report.html} REPLACE` · `CLOSEOUT` | sends the output to a file; closes it |
| `RUNPGM {other.pgm}` | runs another program |
| `DIALOG "Oldest age?" MaxAge NUMERIC` | asks the person a question |
| `SET MISSING = ON` | counts missing values in tables |
| `QUIT` | stops |

## 9. A whole program

This is the outbreak of Oswego, 1940: 75 people at a church supper, 46 ill. The
file is [oswego.csv](manual/oswego.csv). Read the notes, then the commands.

```epi
* Who, among the adults, fell ill after which food?
READ {oswego.csv}

* 1. Look before you count
DISPLAY DBVARIABLES
SELECT AGE = (.)
SELECT

* 2. Choose the people
SELECT AGE >= 15

* 3. Make what you need
RECODE AGE TO AgeBand
  LOVALUE - 39 = "15 to 39"
  40 - HIVALUE = "40 and over"
END

* 4. Answer the question
FREQ ILL
TABLES VANILLA ILL
TABLES VANILLA ILL STRATAVAR=AgeBand
```

It is a good shape for any program: open, look, choose, make, answer. The notes
say **why**. In six months you will thank yourself for them.

## 10. Send a program to Epi Info 7

Leave these additions out of a program that must run in Epi Info 7.

| Added in Sieben | What it does |
|---|---|
| `TABLE1` `DESCRIBE` `TTEST` `CORRELATE` | tables and tests |
| `CLEANNAMES` `CLEANTEXT` `CLEANDATE` `CLEANAGE` `DUPLICATES` `REMOVE EMPTY` | clean the data |
| `RESHAPE` `KEEP` `DROP` `RENAME` `HIDE` `UNHIDE` | arrange the variables |
| `NEAREST` `CLUSTERS` | distance, and cases close in place and time |
| `GRAPHTYPE="Box Plot"` `GRAPHTYPE="Normal Q-Q"` | in `GRAPH`: two more graphs |
| `TRIM` `PROPERCASE` `REPLACE` `DMY` `ADDMONTHS` | functions for text and dates |
| `CHECKS=ON` | in `MEANS`, `TTEST`, `REGRESS`, `LOGISTIC` and `COXPH`: check what the test assumes |
| `ORDER=ON` | in `RECODE`: keep the groups in your order |
| `REF=` | in a model: the group to compare with |
| `EXACT=ON` | in `TABLES`: exact results for large tables in layers |
| `HEADER=` `SOURCE=` `FILL` `PROBLEMS=` | in `READ`: awkward files, and several files at once |
| `ONCE` `UNIQUE` `FOUND=` | in `RELATE`: keys that repeat or do not match |

The menus mark an added command **NEW**. The [command reference](commands.html)
lists every addition. For the rest, it gives the page in CDC's user guide.

## 11. When it goes wrong

Sieben stops at the first mistake, and names the line. What ran before it is
still there.

| It says | It means | Do this |
|---|---|---|
| there is no variable called "Column" | the name is spelt otherwise, or a command above changed the names | look at the list of variables on the left |
| "Ate" already exists | you ran `DEFINE` twice | use **Run all**: it starts afresh |
| `SELECT: 0 of 6 records` | nobody passed | read the note below it, if there is one. Is it Yes/No? Then write `(+)`, not `"Yes"` |
| more records than you hoped | `OR` without brackets, or `NOT` let the missing in | read [Logic](#5-logic) again |

**Run all** opens the file again and runs every line. **Run selection** goes on
from where you are. When in doubt, use **Run all**.

---

Sources: CDC, *Epi Info 7 User Guide*, chapters 13 and 14, for the commands and
functions. Every example here has been run in Sieben.
