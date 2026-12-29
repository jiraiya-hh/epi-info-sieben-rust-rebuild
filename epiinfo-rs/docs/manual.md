# Epi Info Sieben: user manual

This manual shows you how to do the work, from the first form to the final
report. Start with the lesson in part 2. It takes about half an hour and
uses a real outbreak.

![Ask, record, bring together, find out, show](pictures/work.svg)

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
6. [Bring the records together](#6-bring-the-records-together)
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

Sieben can tell you when a new version is out. It asks you once, in the start
window. Say **Yes** and it looks once a day. It sends nothing about you or
your data, and you decide when to update. To change your answer, open
**Tools → Options**.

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

An outbreak asks three questions: *who* fell ill, *when*, and *where*
([Gordis](#sources), p. 33). Here the *where* is known: one supper. If one
food made people ill, this is a **common-vehicle** outbreak: the cases share
one contaminated source. If it was served once, it is also a **single
exposure** (p. 26).

Download the practice file: [oswego.csv](manual/oswego.csv). It has 75
people, one row each. Names are replaced by numbers.

### Open the data

1. Click **Classic Analysis**.
2. Click **Read data…**, then **Choose…**, and pick `oswego.csv`.
3. Click **Insert & Run**.

Output says *75 records, 22 variables*. The Program area below shows the
command that did it. Every dialog writes a command, and that is how you
learn them.

### Who? Count the cases

4. Choose **Statistics → Frequencies**, pick `ILL`, and click **Insert &
   Run**.

You see 46 of 75 ill. The 46 are the *cases*, the numerator. The 75 are the
*people at risk*, the denominator. Divide one by the other and you have the
**attack rate**: 61.3% (p. 32).

### When? Draw the epidemic curve

5. Choose **Graphs → Epi Curve**. Pick `DATEONSET` and set **Interval** to
   `1 hour`. Click **Insert & Run**.

The **epidemic curve** shows when each case began (p. 30). Of the 46 cases,
44 began between 9 at night and 3 in the morning. One steep hill is what a
single, common exposure looks like. Illness that passes from person to
person tends to make several hills.

Two cases stand apart. Look at them, for the odd case is often the clue:

- A boy of 8 fell ill at 3 in the afternoon, before the rest. The file says
  he ate at 11 that morning.
- A woman of 32 fell ill at 10:30 the next morning. Was she a late case? Did
  she catch it from someone who ate the food (a **secondary case**, p. 33)?
  Or did someone write 10:30 for 22:30? The file cannot say. In a real
  outbreak you would ask her.

### How long? Find the incubation period

The **incubation period** runs from infection to the first symptoms (p. 29).
With food, count from the meal. Exposure, onset and incubation period belong
together: know two and you can work out the third (p. 32).

6. Choose **Variables → Assign**. Under **Set**, type a new name:
   `INCUBATION`. Leave **Type** at **Number**. Under **To**, type
   `HOURS(TIMESUPPER, DATEONSET)`: the hours from the meal to the first
   symptoms. Click **Insert & Run**.
7. Choose **Statistics → Means**, pick `INCUBATION`, and click **Insert &
   Run**.

The two dialogs write these lines for you:

```
DEFINE INCUBATION NUMERIC
ASSIGN INCUBATION = HOURS(TIMESUPPER, DATEONSET)
MEANS INCUBATION
```

The median is 4 hours, and the range 3 to 7. The boy who fell ill early
took 4 hours too, so he fits. So short a time points to a toxin already in
the food, more than to germs that must first multiply in the body.

Only 22 of the 46 cases have both times. Say so in your report.

### Which food? Compare the attack rates

8. Choose **Statistics → Tables**. For **Exposures** tick `VANILLA`, for
   **Outcome** pick `ILL`. Click **Insert & Run**.

| Vanilla ice cream | Ill | Not ill | Total | Attack rate |
|---|---:|---:|---:|---:|
| Ate it | 43 | 11 | 54 | 79.6% |
| Did not | 3 | 18 | 21 | 14.3% |

The attack rate among those who ate a food is its **food-specific attack
rate** (p. 32). In Output it is the *Row %* under *Yes*. *Col %* answers
another question: of the people who fell ill, how many ate it? Here 93.5%.

The **risk ratio** divides the two attack rates: 79.6 ÷ 14.3 = 5.57 (95% CI
1.94 to 16.03). People who ate vanilla ice cream were over five times as
likely to fall ill. The interval stays well above 1, so chance is a poor
explanation.

One food proves little until you compare it with the others.

9. Choose **Statistics → Tables** again. Tick `BAKEDHAM`, `SPINACH`,
   `CAKES`, `VANILLA` and `CHOCOLATE`, pick `ILL` for **Outcome**, and click
   **Insert & Run**. The program writes this line for you:

```
TABLES BAKEDHAM SPINACH CAKES VANILLA CHOCOLATE ILL
```

The last table lists the foods together. Look for a food with a high attack
rate in those who ate it *and* a low one in those who did not. Vanilla
stands alone. For every other food the interval includes 1.

### Is it really that food? Cross-tabulate

Chocolate ice cream has a risk ratio of 0.72. Did chocolate protect people?
Many ate both kinds, so look at the two together. This is
**cross-tabulation** (pp. 39–40).

10. Choose **Statistics → Tables**. For **Exposures** tick only `CHOCOLATE`,
    for **Outcome** pick `ILL`, and for **Stratify by** pick `VANILLA`. Click
    **Insert & Run**.

| Attack rate | Ate vanilla | No vanilla |
|---|---:|---:|
| Ate chocolate | 22 of 28 (78.6%) | 3 of 19 (15.8%) |
| No chocolate | 20 of 25 (80.0%) | 0 of 2 (0.0%) |

Read *down* the vanilla column: with or without chocolate, about 80% fell
ill. Chocolate made no difference. Now read *across* each row: with vanilla
many fell ill, without it few did. The adjusted risk ratio for chocolate is
1.01. It only looked protective because most people who skipped chocolate
had eaten vanilla.

Be careful with the last box: it holds two people. One person is left out,
because nobody knows if they ate chocolate.

### What you can say

Vanilla ice cream is the food most likely behind the outbreak. That is a
strong *hypothesis*, not proof. Three people fell ill who said they ate no
vanilla. They may have forgotten, or shared a spoon, or caught it later.
Laboratory tests, and a talk with whoever made the ice cream, would test the
idea.

Then finish the job: control this outbreak, prevent the next one, and write
the report. Gordis lists the usual steps of an investigation in Box 2.2
(p. 39).

### Keep your work

11. Click **Save as…** beside the program. Next week, open it with **Open
    program…** and click **Run all**. New data, same steps.
12. Click **Save report…** above Output. Give it a title and your name, and
    choose where to keep it. **Word** makes a document with the tables and the
    graph: finish it there, or copy from it into your own report. **Web page**
    is one file to send or print.

To have your own words in the report every week, put them in the program:
**More → Heading** for the title of a part, **More → Note** for a paragraph.
The first heading becomes the report's title.

> **If you know Epi Info 7:** RouteOut, in its Output list, sent results to a
> file you named. **Save report…** now does this, so RouteOut is not in the
> menu. The ROUTEOUT command still works in programs: use it when a saved
> program should write the same file each week without a click.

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

### Give every person a number

Names are spelled in two ways, and two people share one name. A number does
neither. Ask for it first, and tick **Required** and **Unique**: Enter then
refuses a number that is already used.

If several teams collect, give each its own letter: A001 for one, B001 for the
other. Then two patients never get the same number.

This number is the **key**. Write it on the laboratory slip and on the visit
form too. Later it is the only thing that tells you they belong to the same
person.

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
   In Analysis, `DROP NAME PHONE` does it before you export. **Share →
   Package for transport (.edp7)…** makes an encrypted file and lets you
   leave fields out. Send its password another way.

## 6. Bring the records together

Nobody needs a network to enter records. Later, all records go to one
computer: the **base**.

![Computers and phones send records to the base, over Wi-Fi or in a locked file](pictures/ways.svg)

Everything here starts from **Share** in Enter. Try it with made-up records
before the real work.

### Computers on the same Wi-Fi

1. At the base, open the form. Choose **Share → Collect with other
   computers…** and click **Start receiving**.
2. Click **Copy the key**. Give it to the others privately.
3. At the other computer, click **Get a form over this Wi-Fi…** and paste the
   key. You do this once.
4. Enter records anywhere. Back on the Wi-Fi, click **Send on this Wi-Fi**.
   The Receive window must be open at the base.

### Computers far away

![The form goes to the others, the locked records come back, then the receipt goes out](pictures/files.svg)

Send the files by email, messenger or USB stick. Only the base can open the
records.

1. At the base, choose **Share → Collect with other computers…** and click
   **Save the form file…**. Send it to the others, once. They open it with
   **Open a received file…**.
2. The others click **Make a file for the base…** and send it.
3. At the base, choose **Share → Open a received file…** and click **Add to
   this project**. Then click **Save the receipt…** and send it back.

If a file is lost, nothing is lost. The next one holds every record the base
has not confirmed.

The first time, Enter shows a password. Write it on paper, and keep the paper
away from the base computer. If that computer is lost, another one can go on in
its place: [what to do then](sending-records.md#if-the-base-computer-is-lost).

### Phones

![Morning: the phone takes the form. All day: no network needed. Evening: it sends the records](pictures/day.svg)

Android phones fill in your form with our free app
[EpiInfoSieben Collect](https://github.com/jiraiya-hh/epi-info-sieben-collect/releases)
(on trial: start with made-up records).

1. In the morning, open the form in Enter. Choose **Share → Collect with
   phones…**, then **Start receiving**.
2. Put each phone on the same Wi-Fi. In the app, press **Scan the base's
   code**. The form is now on the phone.
3. Collect all day. You can close Enter and turn off the laptop.
4. In the evening, on the same Wi-Fi, click **Start receiving** again. On
   each phone, press **Send** and wait for **The base has it**.

Look at the records the window marks: an age out of range, or an ID used
twice. Do not remove questions while phones are out. If the window says the
address is new, scan the code again with each phone.

An iPhone, an iPad or a computer can scan the same code with its camera and fill
in the form as a web page. Send each record at once: the page keeps no copy. The
page does not lock the records on the way, so use your own Wi-Fi with a
password.

Phones that stay far away send locked files, as computers do, with the same app.
[Sending records to the base](sending-records.md) has every
step, and what to do when something goes wrong.

### Two laptops, one survey

Give each a copy of the same project. At the end of the day, open one and
choose **More → Bring in records…**. Records come in once, however often you
repeat it. If both laptops changed the same record, the one saved last wins.

### Files from several places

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

A clinic name or report month above the headings, empty rows, totals and
remarks such as "Prepared by" are left out. Output names each total and
remark with its row number, so look through them once.

Check the count before you go on: it should equal the sum of the files.
Save the combined file in another folder. Otherwise next week's run could
read it as one more clinic.

**Same people, different facts.** One file has the patients, another the
villages or the laboratory results. Link them by a **key**: a column that both
files have, with the same values.

![Patients and laboratory results are linked by the ID they share](pictures/key.svg)

A01 has two tests, so A01 comes twice. A03 has none, so the test is missing.
Four rows, but still three patients: count patients before you link.

Before you link, ask three questions:

1. **Is the key filled in for everyone?** `FREQ PatientID` shows the empty ones.
2. **Is it unique where it must be?** `DUPLICATES PatientID` lists the numbers
   used twice.
3. **Is it written the same way in both files?** To Sieben, `A01`, `A 01`,
   `A-01` and `A1` are four patients. Capitals do not matter.

No single column will do? Use two, such as village and house number:
`RELATE {houses.csv} Village::Village AND House::House`.

Then choose **Data → Relate**.

```
READ {patients.csv}
RELATE {villages.csv} VillageID::VillageID ONCE FOUND=Covered
```

`ONCE` keeps one record for each patient, even when the village list has
several rows for one village (one for each hamlet, for example). `FOUND`
adds a Yes/No variable: is this patient's village on the list?

Output lists the names that found no match, the most frequent first, and
the names on the list that no patient has. Compare the two. A name spelled
in two ways is in both: correct it with **Clean → Clean text**, then link
again.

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
which records appear twice. To look around yourself, click **View data** at the
top: the records open in your browser, where you can sort, filter and search
them. Nothing you do there changes the data.

| You see | Do this |
|---|---|
| Dates that count as text, or came out as `45514` | **Clean → Clean dates** |
| Years with two digits, such as 09-28-93 | **Clean → Clean dates**, tick **Read years with two digits** and check the years |
| An onset after the visit | **Clean → Clean dates**, with **Must not be after** |
| Extra spaces from Excel, or capitals written every way, in many columns | **Clean → Trim and capitals** |
| `M`, `m` and `Male`, or a village spelled two ways | **Clean → Clean text** |
| Ages such as `8 MONTH` or `1yr 3months` | **Clean → Clean ages** |
| "Record 9 looks like a total" | **Data → Delete Records**, so it is not counted as a person |
| One wrong value in one record | **Clean → Change a value** |
| Column names that are long or awkward to type | **Clean → Clean names** |
| A title or a legend above the table | **Read data**: set **Headings are in row** (Relate, Merge and the Dashboard have the same box) |
| Read values as numbers, text, yes/no, dates or groups | **Variables → Change type** |
| Empty rows and columns | **Clean → Remove empty records and variables** |

**Check your dates.** 05/02/2026 is 5 February to some and 2 May to others.
Sieben reads such a column in the order set under **Display → Typing
dates**, unless a date in the column settles it: 25/12/2026 can only be day
first. When there is doubt, Output says how it read them. Compare two or
three with the source before you draw a curve.

In a program, write dates as 2026-12-01: `SELECT Onset >= 2026-12-01`. It
means the same on every computer. If you write 12/01/2026, Output says how it
was read, and a program that mixes both orders stops.

### Try it: a messy line list

Practise on invented data first: 40 patients with watery diarrhoea, typed by
several people. Download [linelist.csv](manual/linelist.csv) and
[villages.csv](manual/villages.csv) into one folder. It takes about 15
minutes.

1. **Read data…**, choose `linelist.csv`. The table has a title above it, and
   Sieben has found the headings in row 3. Click **Insert & Run**. Output
   says two things: the onset dates are still text, and record 41 is a
   total, not a patient.
2. **Clean → Clean names**, **Insert & Run**. `Date of onset` becomes
   `DateOfOnset`.
3. **Data → Delete Records**, type `PatientID = "Total"`. The file itself is
   not changed. 40 records are left.
4. **Clean → Clean text**, choose `HomeVillage` and call the new variable
   `Village`. `riverside` and `RIVERSIDE` are already made the same. Click
   the three suggestions (`Riverside?`, `Hilltop?`, `Lakeview?`), and type a
   dot beside `??`: nobody knows that village. If you have a list of the right
   names, choose it under **Standard list** (here `villages.csv`, column
   `Village`): the names it does not have come first.
5. **Clean → Clean text** again for `Sex`: write `F` beside `Female` and `M`
   beside `male`.
6. **Clean → Clean ages** for `Age`. "8 months" becomes 0.67 years. "unknown"
   becomes missing.
7. **Clean → Clean dates**, choose `DateOfOnset` and call the new variable
   `Onset`. Under **Must not be after** choose `DateOfVisit`, because nobody
   visits a clinic before falling ill. Leave **At most** at 14 days, so that a
   wrong year is seen. Tick **Swap day and month where only
   that fits**.

Output ends with the records to check:

| Patient | Written | Visit | What happened |
|---|---|---|---|
| P007 | 03/05/2025 | 07/03/2025 | Day and month swapped: now 5 March |
| P018 | 03/08/2025 | 09/03/2025 | Day and month swapped: now 8 March |
| P022 | 08/03/2024 | 10/03/2025 | A year too early: probably a typing mistake |
| P035 | 31/02/2025 | 14/03/2025 | No such day: now missing |

Sieben does not guess the last two. You look in the clinic register. Say it
shows 8 March 2025 for P022, and nothing for P035.

8. **Clean → Change a value**: find `P022`, choose `Onset`, type the date.
9. **Data → Relate**, choose `villages.csv`, with `Village` as the key on both
   sides. Riverside is there twice, once for each hamlet, so keep **Link each
   record once**. Output names Palm Grove: a patient's village that is not on
   the list.
10. **Graphs → Epi Curve** for `Onset`, and **Statistics → Frequencies** for
    `Village`.

You should find 39 onsets from 4 to 17 March, most of them from 6 to 10
March. Riverside has the most patients (17). Is that because it is big?
Divide by the population: 17 of 820 people is 21 per 1,000. In Old Market it
is 7 of 1,150, or 6 per 1,000. So Riverside is the place to visit first.

Save the program. It is the record of every repair you made, and next week it
cleans the new file in one click.

### Try it: rows into columns, and back

A stock list often has a row for each batch, so the same medicine comes
several times. That is right for adding up. For a printed list you may want
one row per medicine, with its batches side by side. Three steps take you
there. ORS, with three batches, shows how.

**1. Number the rows.** Sort by date, then count 1, 2, 3 within each item. The
batch that expires first is number 1.

![The rows are sorted by date and numbered 1, 2, 3 within each item](pictures/number.svg)

**2. Turn the rows into columns.** Batch 1 goes to `Qty_1`, batch 2 to `Qty_2`.
`RESHAPE` turns one variable at a time, so do it twice: for the quantities and
for the dates.

![Reshape wide turns the numbered rows into columns; reshape long turns them back](pictures/turn.svg)

**3. Put them side by side.** `RELATE` links the two by the item.

![Quantities and dates are put side by side, linked by the item](pictures/beside.svg)

Download [stock.csv](manual/stock.csv), four medicines in seven batches, and run
the whole program in the same folder:

```
READ {stock.csv}
SORT Item Expiry
DEFINE Batch NUMERIC
ASSIGN Batch = GROUPROWINDEX(Item)
WRITE REPLACE "TEXT" {batches.csv} *
SUMMARIZE Total::SUM(Qty) TO Totals STRATAVAR=Item
RESHAPE WIDE Expiry BY Batch ID=Item
WRITE REPLACE "TEXT" {dates.csv} *
READ {batches.csv}
RESHAPE WIDE Qty BY Batch ID=Item
RELATE Totals Item::Item
RELATE {dates.csv} Item::Item
WRITE REPLACE "TEXT" {items.csv} Item Total Qty_1 Expiry_1 Qty_2 Expiry_2 Qty_3 Expiry_3
```

| Line | What it does |
|---|---|
| `SORT Item Expiry` | puts the batches of an item together, the nearest expiry first |
| `ASSIGN Batch = GROUPROWINDEX(Item)` | counts 1, 2, 3, and starts again at the next item |
| `WRITE … {batches.csv}` | keeps the numbered list, because it is needed twice |
| `SUMMARIZE Total::SUM(Qty) …` | adds up all batches of an item |
| `RESHAPE WIDE Expiry BY Batch ID=Item` | makes `Expiry_1`, `Expiry_2`, `Expiry_3` |
| `RESHAPE WIDE Qty BY Batch ID=Item` | makes `Qty_1`, `Qty_2`, `Qty_3` |
| `RELATE Totals …`, `RELATE {dates.csv} …` | puts the total and the dates beside the quantities |
| `WRITE … {items.csv} Item Total …` | saves the columns in the order you want |

You get:

| Item | Total | Qty_1 | Expiry_1 | Qty_2 | Expiry_2 | Qty_3 | Expiry_3 |
|---|---|---|---|---|---|---|---|
| Amoxicillin 500 mg | 420 | 120 | 28 Feb 2027 | 300 | 31 Aug 2027 | | |
| ORS sachet | 1694 | 14 | 31 Jan 2027 | 680 | 31 Oct 2027 | 1000 | 31 May 2028 |
| Paracetamol 500 mg | 2500 | 2500 | 31 Mar 2028 | | | | |
| Zinc 20 mg | 90 | 90 | 30 Apr 2027 | | | | |

**And back again.** The same picture, from right to left. `RESHAPE LONG` puts the
columns under each other:

```
READ {items.csv}
KEEP Item Expiry_1 Expiry_2 Expiry_3
RESHAPE LONG Expiry_1 Expiry_2 Expiry_3 TO Column Expiry ID=Item
DEFINE Batch NUMERIC
ASSIGN Batch = TXTTONUM(SUBSTRING(Column, 8, 3))
WRITE REPLACE "TEXT" {dates.csv} Item Batch Expiry
READ {items.csv}
KEEP Item Qty_1 Qty_2 Qty_3
RESHAPE LONG Qty_1 Qty_2 Qty_3 TO Column Qty ID=Item
DEFINE Batch NUMERIC
ASSIGN Batch = TXTTONUM(SUBSTRING(Column, 5, 3))
RELATE {dates.csv} Item::Item AND Batch::Batch
SELECT Qty <> (.) OR Expiry <> (.)
WRITE REPLACE "TEXT" {again.csv} Item Batch Qty Expiry
```

| Line | What it does |
|---|---|
| `KEEP …` | leaves only the columns to turn, and the item |
| `RESHAPE LONG … TO Column Expiry` | stacks the dates; `Column` says where each came from |
| `SUBSTRING(Column, 8, 3)` | takes the number from the name: `Expiry_2` gives 2 |
| `RELATE … AND Batch::Batch` | links by item **and** batch, so each date meets its own quantity |
| `SELECT Qty <> (.) OR Expiry <> (.)` | leaves out the empty places |

You have the seven batches again.

With your own list, look first at the highest batch number: `FREQ Batch`. If
an item has five batches, add `Qty_4 Expiry_4 Qty_5 Expiry_5`, or they are
left out. Keep the long list as your working file. Totals, and what expires
soon, are easier there.

**The same steps do other jobs.** Ask two questions: what does one row stand
for now, and what should it stand for?

| You have a row for each | You want a row for each | Number by | Then you can |
|---|---|---|---|
| visit | patient | visit date | subtract the first weight from the second |
| dose of vaccine | child | date of the dose | count the days between two doses |
| laboratory test | patient | test date | compare the first and the last result |
| person | household | age | print one line per house |

For visits, only the names change:

```
READ {visits.csv}
SORT PatientID VisitDate
DEFINE Visit NUMERIC
ASSIGN Visit = GROUPROWINDEX(PatientID)
RESHAPE WIDE Weight BY Visit ID=PatientID
DEFINE Gain NUMERIC
ASSIGN Gain = Weight_2 - Weight_1
LIST PatientID Weight_1 Weight_2 Gain
```

A patient with one visit has no gain: it is missing, not 0.

The other way round, a report often has a column for each month. A chart over
time needs a row for each month:

```
READ {months.csv}
RESHAPE LONG Jan Feb Mar TO Month Cases ID=Clinic
LIST Clinic Month Cases
```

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
| Is the average different? | `MEANS AGE ILL` | Statistics → Means, or T-Test for two groups |
| Did it change in the same people? | `TTEST Before After` | Statistics → T-Test, **The same people twice** |
| Do two numbers move together? | `CORRELATE Age Weight` | Statistics → Correlation |
| Does it hold in men and in women? | `TABLES VANILLA ILL STRATAVAR=SEX` | Statistics → Tables, **Stratify by** |
| Which cause remains when I allow for the others? | `LOGISTIC ILL = VANILLA CHOCOLATE` | Advanced Statistics → Logistic Regression |
| What goes in the report? | `TABLE1 AGE SEX BY ILL` | Statistics → Table 1 |
| Is a number only a code, such as 1 = Drug A? | `TABLE1 (Regimen)` counts each code | Statistics → Table 1. **Variables → Recode** gives each code a name |
| Which group should I compare with? | `REGRESS Score = (Region, REF="East")` | Choose Compare with. Recode keeps text groups in rule order with `ORDER=ON`. |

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

In 2×2 tables, Sieben now puts text Yes before No unless you set the order,
so an old program can give a risk or odds ratio in the opposite direction.

**Check what a test assumes.** A t-test, an ANOVA and a regression each assume
something about the data. Add `CHECKS=ON`, or tick **Check the assumptions** in
the window:

```
MEANS Weight Clinic CHECKS=ON
REGRESS Weight = Age (Clinic) CHECKS=ON
LOGISTIC Ill = Age Clinic CHECKS=ON
COXPH Days = Age Arm * Event (1) CHECKS=ON
```

Look at the plots first, then at the tests. Output says how to read each one,
and what to use if an assumption looks wrong. A large p-value does not prove that
the assumption holds. For a linear regression you get the six plots that R draws,
adjusted means, and a test of whether a number acts alike in every group.

For ordinary logistic regression, check that there are enough events and
that no predictor splits the outcomes perfectly. Look for curves, predictors
that overlap and records that pull the fit. The two plots show average errors
and how much each record matters. Hosmer–Lemeshow checks how well the
probabilities fit. The area under the ROC curve shows how well the model
tells the outcomes apart. These checks need a model without matching or weights.

For Cox regression, look for a change in each effect over time. A small
p-value or a slope in the red line suggests a change. If the variable is
not the exposure, try `STRATAVAR`. To model a changing effect of age, keep
`Age` and add `Age :LN(Days):` when `Days` is the time variable. Run the
checks before adding time functions and without weights.

**An association is not a cause.** The program finds the first. You argue
the second.

Every number is checked against CDC's code and against R. Where Sieben
differs from Epi Info 7, the
[list of differences](../README.md#where-results-differ-from-epi-info-7)
gives both numbers and the reason.

**To take the data to Excel,** choose **Data → Write (Export)** and **Excel
file (.xlsx)**.

### Read and write a command

Each command window shows the command it writes. Read a few, and you will soon
type your own. The language is Epi Info 7's, with additions.

A command says what to do, then to which variables, then how:

```
KMSURVIVAL Days = Arm * Event (1)
```

| Part | Means |
|---|---|
| `KMSURVIVAL` | what to do: draw survival curves |
| `Days` | the result you study: here, the time |
| `= Arm` | what may explain it: here, the groups to compare |
| `* Event (1)` | who had the event: here, those with the value 1 |

Other models read the same way. `LOGISTIC ILL = VANILLA AGE` asks whether
vanilla and age explain the illness.

| Sign | Use it for | Example |
|---|---|---|
| `{ }` | a file | `READ {clinic.csv}` |
| `" "` | words and names of groups | `SELECT Town = "North"` |
| `[ ]` | a variable with a space or a sign in its name | `FREQ [Blood group]` |
| `( )` | in a model or Table 1: this number is a code for groups | `REGRESS Weight = (Clinic)` |
| `*` between two | a pair: in a model, whether they act together | `REGRESS Weight = Age Sex Age*Sex` |
| `*` alone | everything | `LIST *` |
| `*` inside `" "`, after `LIKE` | any letters, or none | `SELECT Town LIKE "North*"` |
| `*` at the start of a line | a note to yourself; it does not run | `* Adults only` |
| `NAME=value` | an option, at the end | `TABLES Milk Ill STRATAVAR=Sex` |
| `END` | the end of `IF` or `RECODE` | |

Write one command on a line. Capitals do not matter in commands and variable
names. Order does: `DEFINE` a variable before you `ASSIGN` to it.

#### Find a word inside a text: LIKE

`=` wants the whole text. `LIKE` is content with a part of it. Put a `*` where
any other letters may stand.

| Write | It finds | Such as |
|---|---|---|
| `Column LIKE "Bev*"` | starts with Bev | Beverage Eat Yes |
| `Column LIKE "*Yes"` | ends with Yes | Egg Salad Eat Yes |
| `Column LIKE "*Salad*"` | has Salad anywhere | Egg Salad Eat No |
| `Code LIKE "A?"` | A and one more letter or digit | A1, but not A12 |

Capitals do not matter: `"*yes"` finds Yes too. The sign is `*`, not the `%`
of SQL.

Use it wherever a condition stands. To keep some records:

```
SELECT Town LIKE "North*"
```

To make groups from the words in a text:

```
DEFINE Food TEXTINPUT
IF Column LIKE "Bev*" THEN
  ASSIGN Food = "Beverage"
ELSE
  ASSIGN Food = "Egg salad"
END
```

To make a Yes/No variable in one line, Yes when the text ends with Yes:

```
DEFINE Ate YN
ASSIGN Ate = Column LIKE "*Yes"
```

**Look for empty texts first.** An empty text is not like anything, so here it
becomes No, not missing. `SELECT Column = (.)` shows the empty ones.

**If you share a program with someone who uses Epi Info 7,** leave out what
Sieben added. Epi Info 7 does not know it. These are the main additions:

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

## 9. Make a dashboard and a map

A dashboard shows many results at once and follows the data as it grows.

1. Click **Visual Dashboard**, then **Open data…**, and choose the project
   or file.
2. Click **Add card** and choose **Frequency**, **Epi curve**, **Table** or
   another. Pick the variables.
3. Drag a card by its title to move it, by its corner to resize it.
4. To look at one district only, use the filter at the top. It applies to
   every card.
5. Click **Save** to keep the dashboard (the first time it asks where), or
   **Save as web page** to share it.

Tick **every 30 s** and it follows data entry live.

**To map cases,** click **Create Maps**, then **Open data…**. If your records
have latitude and longitude, the cases are on the map at once. To shade
districts, choose **Shaded areas** and give a boundary file (`.shp`,
`.geojson` or `.kml`) and the variable that names each area.

- **Move and zoom:** drag the map, and turn the mouse wheel. A circle with a
  number is that many cases; it splits as you go closer. **Whole map** goes
  back.
- **Read it:** point at an area or a case.
- **Street map** puts streets under the cases. It needs the internet the
  first time.
- **See it grow:** under **Map settings**, choose a **Time field** such as the
  date of onset, then press ▶ under the map.
- **Save picture…** keeps the map as you see it, with its legend and scale,
  for a report. **Save** keeps the map itself, to open again with new data.

A map on a dashboard has a **Big map** button that does the same. For work
that needs a full GIS, use QGIS or RustGIS (both free), and bring the areas
back as a `.geojson` file.

A map answers *where?* But dots show only the cases, the numerator, and the
biggest town has the most cases of everything. To compare places you also
need the people at risk, the denominator. Choose **Shaded areas**, and under
**Shade by** choose **Rate per population**. The boundary file must hold the
population of each area.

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
| A program (`.pgm`) | **Open program…**, then **Run all**. To send one back, see [Read and write a command](#read-and-write-a-command) |
| A dashboard (`.cvs7`) or map (`.map7`) | **Open dashboard…** in the Dashboard |
| A form template (`.xml`) | **Templates** in Create Forms |
| A data package (`.edp7`) | **Share → Receive a data package (.edp7)…** in Enter |

After opening a dashboard, read the message at the top. It names each gadget
that has no card, and each card that counts differently from the gadget, such
as one that was weighted.

After an import, compare the number of records with Epi Info 7. Keep the
old program until you have done one full round of work in the new one.

Web surveys are left out. Sieben is a tool for one computer, or a few on one
network. In place of the old Android app, use EpiInfoSieben Collect (section 5).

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
| `[GPS Lat]` | a name with a space or a sign in it |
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

**Words of an outbreak** (pages in [Gordis](#sources))

| Word | Means |
|---|---|
| Attack rate | the ill, divided by everyone at risk (p. 32) |
| Food-specific attack rate | the attack rate among those who ate that food (p. 32) |
| Common-vehicle outbreak | the cases share one contaminated source (p. 26) |
| Epidemic curve | a graph of when each case began (p. 30) |
| Incubation period | the time from infection to the first symptoms (p. 29) |
| Primary case | someone who fell ill from the source itself (p. 33) |
| Secondary case | someone who caught it from a primary case (p. 33) |
| Secondary attack rate | the attack rate among susceptible people exposed only to a primary case (p. 33) |
| Cross-tabulation | the attack rates for two exposures, seen together (pp. 39–40) |

**Read more**

- [Guide](../apps/launcher/src/guide.html): every tool, feature by feature
- [Command reference](commands.html): every command, with an example
- [Analysis explained](analysis-explained.md): what each statistic means
- [Coming from R](coming-from-r.md): commands beside their R functions

### Sources

The outbreak words in this manual follow:

> Celentano DD, Szklo M, Farag YMK. *Gordis Epidemiology*. 7th ed.
> Philadelphia: Elsevier; 2025. Chapter 2, The Dynamics of Disease
> Transmission, pp. 26–40. ISBN 978-0-323-87775-6.

The explanations are in our own words, and any mistake in them is ours. The
authors and publisher have not reviewed or endorsed Epi Info Sieben. The
Oswego data come from CDC's Epi Info 7 sample project; the results are our
own, checked in R.
