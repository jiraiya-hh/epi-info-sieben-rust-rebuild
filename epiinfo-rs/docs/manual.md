# Epi Info Sieben: user manual

This manual shows you how to do the work, from the first form to the final
report. Start with the lesson in part 2. It takes about twenty minutes and
uses a real outbreak.

For one button or one command, look it up in the
[guide](../apps/launcher/src/guide.html) or the
[command reference](commands.html). Both are also under **Help** in every
tool, and work offline.

> **Independent project, not CDC.** Epi Info Sieben is an independent
> rebuild of Epi Info 7. CDC has not made, reviewed or endorsed it. Please
> do not contact CDC about it. Epi Info™ is a trademark of CDC. CDC's own
> program is at <https://www.cdc.gov/epiinfo>.

**Contents**

1. [Install it](#1-install-it)
2. [A first lesson: who got ill, and why?](#2-a-first-lesson-who-got-ill-and-why)
3. [Make a form](#3-make-a-form)
4. [Enter records](#4-enter-records)
5. [Keep the data safe](#5-keep-the-data-safe)
6. [Put several files together](#6-put-several-files-together)
7. [Clean the data](#7-clean-the-data)
8. [Analyse it](#8-analyse-it)
9. [Make a dashboard and a map](#9-make-a-dashboard-and-a-map)
10. [Plan a sample](#10-plan-a-sample)
11. [Move from Epi Info 7](#11-move-from-epi-info-7)
12. [When something goes wrong](#12-when-something-goes-wrong)
13. [Quick reference](#13-quick-reference)

## 1. Install it

Get the file for your computer from the
[download page](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest).
After that you need no internet.

**Windows.** Unzip the folder anywhere, even on a USB stick. Double-click
`EpiInfoSieben.exe`. If Windows says it protected your PC, click **More
info**, then **Run anyway**. Your work is kept in the `Data` folder beside
the programs. To move to another computer, copy the whole folder.

**Mac.** Unzip, and drag **Epi Info Sieben** into Applications. The first
time, macOS blocks it. Click **Done**, open **System Settings → Privacy &
Security**, scroll down and click **Open Anyway**. You do this once.

**Linux.** Unpack the file and run `./install.sh`. Epi Info Sieben appears
in your applications menu.

On Mac and Linux your work is kept in `Documents/EpiInfo`.

**To update,** close every Sieben window and replace the programs with the
new ones. On Windows, keep your old `Data` folder: copy it into the new
folder before you start.

### The start window

![The start window](brand/start-window-light.png)

| Tile | Use it to |
|---|---|
| **Create Forms** | write the questions |
| **Enter Data** | type the records |
| **Classic Analysis** | count, compare and test, with commands you can save |
| **Visual Dashboard** | see tables and charts side by side |
| **Create Maps** | shade areas and plot cases |
| **StatCalc** | calculate from numbers you already have |

Before you start, open **Display** and check two things: the **text size**,
and **Typing dates**. If you write 5 February as 05/02/2026, choose
DD/MM/YYYY.

## 2. A first lesson: who got ill, and why?

On 18 April 1940, people ate a church supper in Oswego, New York. That
night many of them fell ill. CDC has taught outbreak investigation with
this story for decades. You will find the food most likely behind it.

Download the practice file: [oswego.csv](manual/oswego.csv). It has 75
people, one row each. Names are replaced by numbers.

### Open the data

1. Click **Classic Analysis**.
2. Click **Read data…**, then **Choose…**, and pick `oswego.csv`.
3. Click **Insert & Run**.

Output says *75 records, 22 variables*. The Program area below shows the
command that did it. Every dialog writes a command, and that is how you
learn them.

### Count

4. Choose **Statistics → Frequencies**, pick `ILL`, and click **Insert &
   Run**.

You see 46 of 75 ill: an attack rate of 61.3%.

### Look at time

5. Choose **Graphs → Epi Curve**. Pick `DATEONSET` and set **Interval** to
   `1 hour`. Click **Insert & Run**.

Most cases fall between 9 at night and 3 in the morning. A single steep
hill suggests that everyone met the cause at about the same time: one meal.
One case at 3 in the afternoon came before the rest. Ask about that person.
In an outbreak the odd case is often the clue.

### Compare the foods

6. Choose **Statistics → Tables**. For **Exposures** tick `VANILLA`, for
   **Outcome** pick `ILL`. Click **Insert & Run**.

| Vanilla ice cream | Ill | Not ill | Attack rate |
|---|---:|---:|---:|
| Ate it | 43 | 11 | 79.6% |
| Did not | 3 | 18 | 14.3% |

The risk ratio is 5.57 (95% CI 1.94 to 16.03). People who ate vanilla ice
cream were over five times as likely to fall ill. The interval stays well
above 1, so chance is a poor explanation.

One food proves little until you compare it with the others. Choose
**Statistics → Tables** again. Tick `BAKEDHAM`, `SPINACH`, `CAKES`,
`VANILLA` and `CHOCOLATE`, pick `ILL` for **Outcome**, and click
**Insert & Run**. The program writes this line for you:

```
TABLES BAKEDHAM SPINACH CAKES VANILLA CHOCOLATE ILL
```

The last table lists the foods together. Vanilla stands alone. For every
other food the interval includes 1.

### Keep your work

7. Click **Save as…** beside the program. Next week, open it with **Open
   program…** and click **Run all**. New data, same steps.
8. Click **Save as web page** above Output. That one file holds the
   tables and the graph. Send it, or print it.

You have done an outbreak analysis. The rest of this manual does the same
with your own data.

## 3. Make a form

Write the questions on paper first. Ask only what you will use.

### Start a project

1. Click **Create Forms**.
2. Under **New project**, type a **Name**, such as `Cholera survey`.
3. Beside **Start with**, choose **Blank form**. (**Clinic** gives you
   patients with visits, ready to change.)
4. Name the **First form**, such as `Cases`. Click **Create**.

A project is one file. It holds your forms and their records.

### Add the questions

Click **+ Add field**. Choose the type, type the question and press
**Enter**. The program names the field for you, and is ready for the next.

Pick the type with care. It decides what you can analyse later.

| You ask | Type |
|---|---|
| Name, or anything in words | Text |
| Age, weight, temperature | Number |
| Date of onset | Date |
| Ill? Vaccinated? | Yes/No |
| Sex, village, outcome | Legal values, or Comment legal for codes such as `1- Male` |
| Patient number | Text (uppercase), with **Required** and **Unique** ticked |
| A heading | Label / title |

Use a list wherever you can. If ten people type a village name, you get
ten spellings.

Drag a question to move it. **Ctrl+D** copies one (**⌘D** on a Mac).
**Ctrl+Z** takes back a change to the layout.

### Stop mistakes before they happen

Double-click a question to open **Properties**.

- **Required**: the record cannot be saved without it.
- **Min and Max**, or **Earliest and Latest** for a date: an age of 230 is
  refused.
- **Rules → Show only if**: ask about pregnancy only when Sex is female.
- **Rules → Check**: onset may not be later than the interview.

Epi Info 7 calls this check code. For more than the rules give you, click
**Check Code…**.

### Try it before you trust it

Click **Preview** and fill the form in as a tired person would. Then click
**Enter data**, enter three made-up records, and analyse them. If you
cannot answer your question from three records, three hundred will not help.
Delete them when you are done.

For work without a computer, open **Enter Data** and choose **More → Print
→ Blank form**.

## 4. Enter records

Open **Enter Data**, click **Open…** and choose the project.

Type the answer, press **Tab**, type the next. You need no mouse. When the
page is full, press **Ctrl+S** to save and **Ctrl+N** for a new record. On a
Mac, use **⌘** for **Ctrl**.

- **Dates.** Type them the way you chose under **Display → Typing dates**.
  The program shows the date in words, such as *10 Dec 2026*. Look at it.
- **Red text** means the answer cannot be right. The message says why.
  Nothing is saved until you fix it.
- **Beside Save** you read *Saved*, *Not saved yet*, or which field to fix.
- **Unknown?** Leave it empty. Do not type 99 or "unknown" in a number
  field, or it will count in your averages.

**To find a record,** press **Ctrl+F**. Type part of a name between stars:
`*heart*`. For either of two names: `Smith OR Doe`. For a number: `<10`.

**To delete a record,** click **Delete**. It is marked, not lost, and
**Undelete** brings it back.

If the computer stops, open the form again. Sieben offers you the record
you were typing.

## 5. Keep the data safe

One file holds your survey. Three habits protect it.

1. **Back up every day.** Choose **More → Back up project…** and save the
   copy on a USB stick, not on the same laptop.
2. **Lock the computer.** A project file is not encrypted: anyone who has
   the file can read the names in it. Set a password on the computer and
   turn on disk encryption (BitLocker, FileVault or LUKS).
3. **Send less.** Before you share data, leave out names and phone numbers.
   In Analysis, `DROP NAME PHONE` does it before you export. **More →
   Package for transport (.edp7)…** makes an encrypted file and lets you
   leave fields out. Send its password another way.

**Two laptops, one survey?** Give each a copy of the same project. At the
end of the day, open one and choose **More → Bring in records…**. Records
come in once, however often you repeat it. If both laptops changed the same
record, the one saved last wins.

**Several people at once, or clinics with poor internet?** The guide has
the steps, under *Several people at once* and *Working without steady
internet*. You need someone who can look after a PostgreSQL server.

## 6. Put several files together

Two jobs look alike but are not.

**Same questions, different places.** Each clinic sends the same columns.
Put the rows under each other:

1. In Analysis choose **Data → Combine files**.
2. Click **Add files…** or **Add a folder…**.
3. Tick **Add a column with the file name** and call it `Clinic`.
4. Click **Check**. It lists each file with its count and names any column
   that differs. Click **OK**.

One line does the same, and works again next week:

```
READ {clinic_*.csv} SOURCE=Clinic
```

Check the count before you go on: it should equal the sum of the files.
Save the combined file in another folder. Otherwise next week's run could
read it as one more clinic.

**Same people, different facts.** One file has the patients, another the
villages or the laboratory results. Join them with a key they share: choose
**Data → Relate**.

```
READ {patients.csv}
RELATE {villages.csv} VillageID::VillageID
```

Output lists the keys that found no match. Read that list. It usually
shows typing mistakes.

## 7. Clean the data

Never change the original file. Write each repair as a command. Then you
can show what you did, and do it again.

Look first:

```
DISPLAY DBVARIABLES
DESCRIBE *
DUPLICATES PatientID VisitDate
```

These show the type of each variable, how many values are missing, and
which records appear twice.

| You see | Do this |
|---|---|
| Dates that count as text | **Variables → Change type**, or read the note below |
| Ages such as `8 MONTH` or `1yr 3months` | **Clean → Clean ages** |
| Dates that came out as `45514` | **Clean → Convert Excel dates** |
| Column names with spaces and signs | **Clean → Clean names** |
| Empty rows and columns | **Clean → Remove empty records and variables** |

**Check your dates.** 05/02/2026 is 5 February to some and 2 May to others.
Sieben reads such a column in the order set under **Display → Typing
dates**, unless a date in the column settles it: 25/12/2026 can only be day
first. When there is doubt, Output says how it read them. Compare two or
three with the source before you draw a curve.

### Make groups

To turn ages into groups, choose **Variables → Recode**, or type:

```
RECODE AGE TO AgeGroup
	LOVALUE - 14 = "0-14"
	15 - 44 = "15-44"
	45 - HIVALUE = "45+"
END
FREQ AgeGroup
```

This works for ages in whole years. An age of 14.5 falls between two groups
and stays missing, so check that the total is still complete.

**A missing value is not a No.** In `IF Age >= 15 THEN … ELSE …`, a person
with no age goes to ELSE, as in Epi Info 7. Output tells you how many. Keep
them out with `SELECT Age <> (.)` first, or give them a group of their own.

## 8. Analyse it

Ask in this order. Each answer shapes the next question.

| Question | Command | Menu |
|---|---|---|
| How many? | `FREQ ILL` | Statistics → Frequencies |
| Who? | `FREQ SEX AgeGroup` | Statistics → Frequencies |
| When? | `GRAPH DATEONSET GRAPHTYPE="Epi Curve" INTERVAL="1 day"` | Graphs → Epi Curve |
| Where? | `MAP …` | Maps |
| Is this group different? | `TABLES VANILLA ILL` | Statistics → Tables |
| Is the average different? | `MEANS AGE ILL` | Statistics → Means |
| Does it hold in men and in women? | `TABLES VANILLA ILL STRATAVAR=SEX` | Statistics → Tables, **Stratify by** |
| Which cause remains when I allow for the others? | `LOGISTIC ILL = VANILLA CHOCOLATE` | Advanced Statistics → Logistic Regression |
| What goes in the report? | `TABLE1 AGE SEX BY ILL` | Output → Table 1 |

**To look at some records only,** use `SELECT`. It stays on until you
cancel it, and forgetting that is the commonest mistake in Analysis.

```
SELECT AGE < 5
FREQ ILL
SELECT
```

`SELECT` alone brings everyone back.

**Reading a 2×2 table.** In a cohort or an outbreak where you know everyone
who was exposed, use the *risk ratio*. In a case-control study, use the *odds
ratio*. A ratio of 1 means no difference. Read the interval before the
p-value: it shows how large or small the effect could be. If a cell is
small, Sieben tells you to use the exact results.

**An association is not a cause.** The program finds the first. You argue
the second.

Every number is checked against CDC's code and against R. Where Sieben
differs from Epi Info 7, the
[list of differences](../README.md#where-results-differ-from-epi-info-7)
gives both numbers and the reason.

**To take the data to Excel,** choose **Data → Write (Export)** and **Excel
file (.xlsx)**.

## 9. Make a dashboard and a map

A dashboard shows many results at once and follows the data as it grows.

1. Click **Visual Dashboard**, then **Open data…**, and choose the project
   or file.
2. Click **Add card** and choose **Frequency**, **Epi curve**, **Table** or
   another. Pick the variables.
3. Drag a card by its title to move it, by its corner to resize it.
4. To look at one district only, use the filter at the top. It applies to
   every card.
5. Click **Save** to keep the dashboard, or **Save as web page** to share it.

Tick **every 30 s** and it follows data entry live.

**To map cases,** click **Create Maps**. If your records have latitude and
longitude, choose **Points**. To shade districts, choose **Shaded areas**
and give a boundary file (`.shp`, `.geojson` or `.kml`) and the variable
that names each area.

Counts follow population: the biggest town has the most cases of
everything. To compare places, choose **Rate per population**.

A dot on a map can point to a house. Before you share a map, make sure
nobody can be found on it.

## 10. Plan a sample

StatCalc answers questions that need no data file.

How many people must you ask to estimate a coverage of about half, within 5
points?

1. Click **StatCalc**, then **Population survey**.
2. Set the **Population size**, an **Expected frequency** of 50% and a
   **Margin of error** of 5%.
3. Read the 95% line: 384 for a large population.

If you do not know what to expect, use 50%. It gives the largest sample. If
you sample villages and then people within them, raise the **design
effect**, because neighbours resemble each other. Add some for people who
are out or refuse.

The other tabs work out samples for cohort and case-control studies, 2×2
tables, trends and matched pairs.

## 11. Move from Epi Info 7

Your files come with you, and the originals are never changed.

| You have | Do this |
|---|---|
| A project (`.prj`, `.mdb`) to go on with | **Enter Data → Choose and import…** makes a copy to work in |
| A project you only want to analyse | **Read data…** in Analysis opens it as it is |
| A program (`.pgm`) | **Open program…**, then **Run all** |
| A dashboard (`.cvs7`) or map (`.map7`) | **Open dashboard…** in the Dashboard |
| A form template (`.xml`) | **Templates** in Create Forms |
| A data package (`.edp7`) | **More → Receive a data package (.edp7)…** in Enter |

After an import, compare the number of records with Epi Info 7. Keep the
old program until you have done one full round of work in the new one.

Web surveys and the Android app are left out. Sieben is a tool for one
computer, or a few on one network.

## 12. When something goes wrong

| What you see | What to do |
|---|---|
| The Mac says the app cannot be opened | See part 1. **Open Anyway** appears only after you have tried to open the app. |
| Windows says it protected your PC | **More info**, then **Run anyway**. |
| A record will not save | Click the message beside **Save**. It takes you to the field. |
| The count is too small | A `SELECT` is still on. Type `SELECT` alone and run it. |
| The count is too large | A combined file may sit among its own inputs, or a key repeats in **Relate**. Read the notes in Output. |
| Dates are wrong or count as text | Set **Display → Typing dates**, and read the file again. The note under READ says what happened. |
| A variable is not found | Check its spelling in **Variables**. After `READ`, variables you defined are gone. |
| A run takes too long | Click **Stop**. Try the command on fewer records with `SELECT`. |
| The window closed while you worked | Open it again. Enter and Analysis offer your unsaved work. |

Still stuck?
[Open an issue](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/issues).
Say what you did, what you expected and what happened. Give the version
from **Help → About**. Issues are public: never attach real patient data.

## 13. Quick reference

**Keys**

| Key (use ⌘ on a Mac) | Where | Does |
|---|---|---|
| Tab | Enter | next question |
| Ctrl+S | Enter | save |
| Ctrl+N | Enter | new record |
| Ctrl+F | Enter | find |
| Page Up, Page Down | Enter | previous, next record |
| Ctrl+D | Form Designer | copy the question |
| Ctrl+Z, Ctrl+Y | Form Designer | undo, redo |
| Ctrl+O | Analysis | read data |
| Ctrl+Enter | Analysis | run all |

**Signs in conditions**

| Write | Means |
|---|---|
| `(+)` | Yes |
| `(-)` | No |
| `(.)` | missing |
| `<>` | not equal |
| `AND` `OR` `NOT` | combine conditions |

**Words**

| Word | Means |
|---|---|
| Project | one file with your forms and records |
| Form | a set of questions; it becomes a table |
| Field, variable | one question in Enter, one column in Analysis |
| Record | one person, visit or household; one row |
| Program | a saved list of commands (`.pgm`) |
| Check code | rules that run while you type |

**Read more**

- [Guide](../apps/launcher/src/guide.html): every tool, feature by feature
- [Command reference](commands.html): every command, with an example
- [Analysis explained](analysis-explained.md): what each statistic means
- [Coming from R](coming-from-r.md): commands beside their R functions
