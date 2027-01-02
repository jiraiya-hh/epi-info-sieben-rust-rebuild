# Epi Info Sieben: user manual

Epi Info Sieben is a free, offline rebuild of Epi Info 7. This manual
follows an investigation from the question you ask to the report you send.

> **Independent project, not CDC.** Epi Info Sieben is an independent
> rebuild of Epi Info 7. CDC has not made, reviewed or endorsed it. Please
> do not contact CDC about it. Epi Info™ is a trademark of CDC. CDC's own
> program is at <https://www.cdc.gov/epiinfo>.

- **New here?** Start with [part 2](#2-a-first-lesson-who-got-ill-and-why). Allow about half an hour.
- **Already have a data file?** Open it in [part 6](#6-get-the-data-ready).
- **Coming from Epi Info 7?** See [part 9](#9-move-from-epi-info-7).

![Ask, record, bring together, find out, show](pictures/work.svg)

**Contents**

1. [Install it](#1-install-it)
2. [A first lesson: who got ill, and why?](#2-a-first-lesson-who-got-ill-and-why)
3. [Plan](#3-plan)
4. [Make the form](#4-make-the-form)
5. [Collect](#5-collect)
6. [Get the data ready](#6-get-the-data-ready)
7. [Find the answer](#7-find-the-answer)
8. [Report and share](#8-report-and-share)

**Look it up**

9. [Move from Epi Info 7](#9-move-from-epi-info-7)
10. [When something goes wrong](#10-when-something-goes-wrong)
11. [Quick reference](#11-quick-reference)
12. [Worked example: rows into columns, and back](#12-worked-example-rows-into-columns-and-back)

## 1. Install it

Download the [file for your computer](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest).
You can then work offline.

**Windows.** Unzip anywhere, even on a USB stick. Double-click `EpiInfoSieben.exe`.
If Windows says it protected your PC, click **More info**, then **Run anyway**.
Your work is in `Data` beside the programs. To move it, copy the whole folder.

**Mac.** Unzip and drag **Epi Info Sieben** into Applications. The first time macOS blocks it,
click **Done**. Open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

**Linux.** Unpack and run `./install.sh`. Open Epi Info Sieben from your applications menu.
On Mac and Linux your work is in `Documents/EpiInfo`.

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

How do you write 5 February? For 05/02/2026, choose DD/MM/YYYY under **Display → Typing dates**.
Check the **text size** under **Display** too. Every tool has an offline guide and command reference under **Help**.

**Updates.** The start window asks once about updates. Choose **Yes** for a daily check.
It sends nothing about you or your data. Change your answer under **Tools → Options**.
To update, close all Sieben windows and replace the programs. On Windows, copy the old `Data` folder
into the new folder before you start.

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

## 3. Plan

Which village should the team visit first? Several clinics have seen patients with watery diarrhoea.
Write the question down. *Which village has the most patients in proportion to its population?*

**Whom will you count?** Agree on the symptoms, dates and area that define a case.
Use the same rules at every clinic. Count patients by home village and find each village's population.
A large village has a head start if you compare counts alone.

**What does one row stand for?** Here, one patient. A patient who returns tomorrow still counts once.
To follow treatment, keep a separate row for each visit with the same patient number.

**Do you need names and phone numbers?** Leave them out unless you need them for follow-up.
Write the questions on paper, including where the patient lives and when the illness began.

### How many people do you need?

Count every case you can find. For a survey, you can ask a sample.
How many people would you need to estimate vaccination coverage to within 5 percentage points?

1. Click **StatCalc**, then **Population survey**.
2. Set **Population size**, **Expected frequency** of 50% and **Margin of error** of 5%.
3. Read the 95% line. For a large population the answer is 384.

Use 50% if unsure. It gives the largest sample. If you sample villages, then people within them,
raise the **design effect** because neighbours resemble each other. Allow for absences and refusals.

The other tabs work out samples for cohort and case-control studies, 2×2 tables, trends and matched pairs.

**Before you go on**

- You know who counts as a case and which populations to compare.
- You know what one row means and why you need each question.

## 4. Make the form

How will you count patients by village? Give the village its own field and a list of village names.
If ten people type a name, you get ten spellings.
Start a project, the file that holds your forms and records.

1. Click **Create Forms**. Under **New project**, type a **Name**, such as `Cholera survey`.
2. Beside **Start with**, choose **Blank form**. **Clinic** gives you patients with visits, ready to change.
3. Name the **First form**, such as `Cases`. Click **Create**.

Click **+ Add field**. Choose the type, type the question and press **Enter**.
Sieben names the field. The type determines what you can analyse.

| You ask | Type |
|---|---|
| An answer in words | Text |
| Age, weight, temperature | Number |
| Date of onset | Date |
| Ill? Vaccinated? | Yes/No |
| Sex, village, outcome | Legal values, or Comment legal for codes such as `1- Male` |
| Patient number | Text (uppercase), with **Required** and **Unique** ticked |
| A heading | Label / title |

Drag to move a question. **Ctrl+D** copies it (**⌘D** on a Mac). **Ctrl+Z** undoes a layout change.
For more room, **Full screen** or **F11** shows only the page and its tools. **Esc** brings the window back.

### Give every person a number

Two patients can share a name. Ask for their number first. On the patient form, **Required** and
**Unique** rule out blanks and repeats. Give each team its own letter, as in A001 and B001.

Copy that number to the laboratory slip and every visit form. It is the **key** linking them to the patient.
Allow it to repeat on the visit form.

### Stop mistakes before they happen

Double-click a question to open **Properties**.

- Set **Min and Max** to rule out an age of 230. For dates, use **Earliest and Latest**.
- Use **Rules → Show only if** to ask about pregnancy only when Sex is female.
- Use **Rules → Check** to prevent an onset after the interview.

Epi Info 7 calls this check code. For more complex rules, click **Check Code…**.

### Try three records

Click **Preview** and try to enter a wrong answer. Then click **Enter data**, enter three
made-up records and analyse them. If the form leaves out the village, three hundred records will not help.
Delete the practice records. For paper copies, use **More → Print → Blank form** in **Enter Data**.

**Before you go on**

- The patient form refuses a repeated number.
- You have counted the practice patients by village and deleted their records.

## 5. Collect

### Before the first real record

What if you lose the laptop? Lock it with a password and turn on disk encryption (BitLocker, FileVault or LUKS).
Anyone with a copy of the project file can read it. The file itself is not encrypted.
**Back up every day.** In Enter, choose **More → Back up project…**. Save the copy on a USB stick away from the laptop.

### Enter records

Open **Enter Data**, click **Open…** and choose the project. Press **Tab** after each answer,
**Ctrl+S** to save and **Ctrl+N** for a new record. On a Mac use **⌘** for **Ctrl**.

- Type dates as set under **Display → Typing dates**. Check the words shown, such as *10 Dec 2026*.
- Leave unknown answers empty. Never type "unknown" or 99 in a number field. A 99 counts in the average.
- Check beside **Save** for *Saved*, *Not saved yet* or a field to fix. Red errors prevent saving.

Press **Ctrl+F** to find a record. Try `*heart*` for part of a word, `OR` for alternatives or `<10`
for a number below 10. **Delete** marks a record. **Undelete** brings it back.
If the computer stops, reopen the form. Sieben offers you the record you were typing.

### Bring the records together

Choose one computer to hold all the records. This is the **base**. Try sending made-up records first.

![Computers and phones send records to the base, over Wi-Fi or in a locked file](pictures/ways.svg)

Start under **Share** in Enter. The others can work offline. With either computer method below,
you cannot send forms with pictures and the others cannot delete records.

### Computers on the same Wi-Fi

1. At the base, open the form. Choose **Share → Collect with other
   computers…** and click **Start receiving**.
2. Click **Copy the key**. Give it to the others privately.
3. At the other computer, click **Get a form over this Wi-Fi…** and paste the
   key. Click **Connect**, choose the form, type your place and click
   **Take the form and open it**. Do this once.
4. Enter records anywhere. Back on the Wi-Fi, keep the Receive window open
   at the base. On the other computer, click **Send on this Wi-Fi**, check
   the counts and click **Back up and send**.

### Computers far away

![The form goes to the others, the locked records come back, then the receipt goes out](pictures/files.svg)

Send files by email, messenger or USB stick. Only the base can open the records.

1. At the base, choose **Share → Collect with other computers…** and click
   **Save the form file…**. Send it to the others once, and again whenever the form
   changes. They open it with **Open a received file…**.
2. The others click **Make a file for the base…** and send it.
3. At the base, choose **Share → Open a received file…** and click **Add to
   this project**. Then click **Save the receipt…** and send it back.
4. The others choose **Open a received file…** to open the receipt. The
   next file includes every record the base has yet to confirm.

The first time you save the form file, Enter shows a password. Write it on
paper. Keep it away from the base and never send it with the file. Keep a copy of the form
file too. You need both [if you lose the base](sending-records.md#if-the-base-computer-is-lost).

### Phones

![Morning: the phone takes the form. All day: no network needed. Evening: it sends the records](pictures/day.svg)

On Android use the free [EpiInfoSieben Collect](https://github.com/jiraiya-hh/epi-info-sieben-collect/releases)
app. Both the app and the browser page are on trial. Start with made-up records.

1. In the morning, open the form in Enter. Choose **Share → Collect with phones…**, then **Start receiving**.
2. Join the same Wi-Fi on each phone. In the app press **Scan the base's code** to take the form.
3. Collect all day. You can close Enter and turn off the laptop.
4. In the evening, on the same Wi-Fi, click **Start receiving** again. On each phone, press **Send**
   and wait for **The base has it**.

Check marked records for repeated IDs or ages out of range. Do not remove questions while phones
are out. If the address changes, scan again on every phone. Check the records at the base before clearing a phone.

**Using a browser?** Scan the same code on an iPhone, iPad or computer. Stay on the base's Wi-Fi
with the base receiving. Send each record and wait for **The base has it** before closing the page.
It keeps no copy and sends without encryption. Use your own Wi-Fi with a password.

Distant Android phones can send locked files. See [Sending records to the base](sending-records.md)
for the steps, form changes and connection problems.

### Two laptops, one survey

Give each a copy of the same project. At day's end, open one and choose **More → Bring in records…**.
Repeating this adds no duplicates. If both changed a record, the one saved last wins.

**Before you go on**

- The number received at the base agrees with the number sent.
- You have checked the records Enter marked and backed up the base.

## 6. Get the data ready

### Try it with a messy line list

How many patients did the clinics see? The last row says 40. Count that row too and you get 41.

Save [linelist.csv](manual/linelist.csv) and
[villages.csv](manual/villages.csv) in one folder.
These invented records cover patients with watery diarrhoea. Allow about 15 minutes.
Open **Classic Analysis**. Keep the originals unchanged. Save each repair as a command.
For your own file, start with **Read data…** or [combine files from several clinics](#several-clinics-one-table).

1. **Read data…**, choose `linelist.csv`. The table has a title above it.
   Sieben has found the headings in row 3. Click **Insert & Run**.
   Output says the onset dates are text and record 41 is a total.
2. **Clean → Clean names**, **Insert & Run**. `Date of onset` becomes `DateOfOnset`.
3. **Data → Delete Records**, type `PatientID = "Total"`. The file stays unchanged. You have 40 patients.
4. **Clean → Clean text**, choose `HomeVillage` and name the new variable `Village`. Sieben already
   treats `riverside` and `RIVERSIDE` alike. Click `Riverside?`, `Hilltop?` and `Lakeview?`. Type a dot
   beside `??`: nobody knows that village. If you have a list of the right names, choose it under
   **Standard list** (here `villages.csv`, column `Village`). Names it does not have come first.
5. **Clean → Clean text** again for `Sex`. Write `F` beside `Female` and `M` beside `male`.
6. **Clean → Clean ages** for `Age`. "8 months" becomes 0.67 years. "unknown" becomes missing.
7. **Clean → Clean dates**, choose `DateOfOnset` and call the new variable `Onset`. Under **Must not be after**
   choose `DateOfVisit` because the visit was for this illness. Leave **At most** at 14 days to catch
   a wrong year. Tick **Swap day and month where only that fits**.

Output ends with the records to check:

| Patient | Written | Visit | What happened |
|---|---|---|---|
| P007 | 03/05/2025 | 07/03/2025 | Day and month swapped: now 5 March |
| P018 | 03/08/2025 | 09/03/2025 | Day and month swapped: now 8 March |
| P022 | 08/03/2024 | 10/03/2025 | A year too early: probably a typing mistake |
| P035 | 31/02/2025 | 14/03/2025 | No such day: now missing |

Check the last two in the clinic register. Suppose it shows 8 March 2025 for P022 and nothing for P035.

8. **Clean → Change a value**. Find `P022`, choose `Onset` and type the date.
9. **Data → Relate** looks up each village and puts its population beside the patient.
   Choose `villages.csv` with `Village` as the key on both sides. Keep **Link each record once**
   because Riverside appears twice, once per hamlet. Output names Palm Grove, missing from the list.
10. **Graphs → Epi Curve** for `Onset` and **Statistics → Frequencies** for `Village`.

Expect 40 patients and 39 dates of onset. Click **Save as…** beside the program.
Keep the results for [part 7](#7-find-the-answer). Here is how to prepare your own files.

### Several clinics, one table

Do the files have the same questions about different people? Put the rows
under each other before you clean them. That way you make each repair once.

1. In Analysis choose **Data → Combine files**.
2. Click **Add files…** or **Add a folder…**.
3. Tick **Add a column with the file name** and call it `Clinic`.
4. Click **Check**. It lists each file with its count and names any column
   that differs. Click **OK**.

One line does the same, and works again next week: `READ {clinic_*.csv} SOURCE=Clinic`.
It takes every file whose name begins with `clinic_`.

Sieben skips clinic names and months above the headings, empty rows, totals and remarks such as
"Prepared by". Check the row numbers of skipped totals and remarks in Output.
The count should equal the sum of the clinic counts. Save the result in another folder or next week's run
could count it as another clinic.

### Look first, then repair

Click **View data** at the top. Sort, filter and search in your browser
without changing the data. Check the types of the variables and the gaps.
For a file with one row per patient per visit date, look for repeated pairs.

```
DISPLAY DBVARIABLES
DESCRIBE *
DUPLICATES PatientID VisitDate
```

| You see | Do this |
|---|---|
| Dates that count as text, or came out as `45514` | **Clean → Clean dates** |
| Years with two digits, such as 09-28-93 | **Clean → Clean dates**, tick **Read years with two digits** and check the years |
| An onset after the visit | **Clean → Clean dates**, with **Must not be after** |
| Extra spaces from Excel, or capitals written every way, in many columns | **Clean → Trim and capitals** |
| `M`, `m` and `Male`, or a village spelt two ways | **Clean → Clean text** |
| Ages such as `8 MONTH` or `1yr 3months` | **Clean → Clean ages** |
| "Record 9 looks like a total" | **Data → Delete Records**, so it is not counted as a person |
| One wrong value in one record | **Clean → Change a value** |
| Column names that are long or awkward to type | **Clean → Clean names** |
| A title or a legend above the table | **Read data**: set **Headings are in row** (Relate, Merge and the Dashboard have the same box) |
| Read values as numbers, text, yes/no, dates or groups | **Variables → Change type** |
| Empty rows and columns | **Clean → Remove empty records and variables** |

**Check your dates.** Is 05/02/2026 5 February or 2 May? Sieben follows **Display → Typing dates**
unless another date in the column settles it. For example, 25/12/2026 must be day first.
Check the note in Output and compare a few dates with the source before drawing a curve.

In a program, write dates as 2026-12-01: `SELECT Onset >= 2026-12-01`. It means the same on every
computer. If you write 12/01/2026, Output says how it was read. A program that mixes both orders stops.

### Link two files

![Patients and laboratory results are linked by the ID they share](pictures/key.svg)

How many patients? A01 has two tests and appears twice. A03 has none and stays with a missing result.
Four rows, three patients. Count patients before linking. Check the **key** the files share.

1. **Is it filled in?** `FREQ PatientID` shows the gaps.
2. **Is it unique where it must be?** `DUPLICATES PatientID` lists repeats.
3. **Is it written the same way?** `A01`, `A 01`, `A-01` and `A1` are four different patients
   to Sieben. Capitals do not matter.

Open the patient file. Choose **Data → Relate**, pick the other file and select the key in each.
Compare unmatched names in Output. If a village appears under two spellings, check the source,
correct it with **Clean → Clean text** and link again.

No single column will do? Use two: `RELATE {houses.csv} Village::Village AND House::House`.
For the choice between `RELATE` and `MERGE`, see [Analysis explained](analysis-explained.md), section 4.

Need one row per patient with visits side by side?
[Part 12](#12-worked-example-rows-into-columns-and-back) turns rows into columns and back.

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

Use whole years here. An age of 14.5 falls between groups and becomes missing. If cleaning gives you
fractions of a year, [take the whole years](language.html#recode-make-groups) before grouping. Check the total.

**A missing value is not a No.** In `IF Age >= 15 THEN … ELSE …`, a missing age goes to ELSE,
as in Epi Info 7. Output gives the count. Make a separate group or run `SELECT Age <> (.)` first.
Run `SELECT` alone afterwards to bring everyone back.

**Before you go on**

- You can explain changes in the count and have checked doubtful dates and unmatched keys.
- You have the originals and a program that repeats your repairs.

## 7. Find the answer

Riverside has 17 patients and Old Market has 7. Is Riverside worse off, or just bigger?
Divide each count by the village population and multiply by 1,000.

| Village | Patients | Population | Patients per 1,000 |
|---|---:|---:|---:|
| Riverside | 17 | 820 | 21 |
| Hilltop | 9 | 640 | 14 |
| Lakeview | 5 | 430 | 12 |
| Old Market | 7 | 1,150 | 6 |
| Green Valley | 0 | 510 | 0 |

Riverside is worse off. It has fewer people than Old Market and more than three times the rate. Visit it first.
Two patients are in no row: one village is unknown, and Palm Grove is not on the list.

Where does 820 come from? The list gives it for both hamlets of Riverside. It is the whole village, so do
not add them. A wrong denominator misleads as surely as a wrong count.

### How many, who and when?

Make age groups from the cleaned age, as in [Make groups](#make-groups). Then use
**Statistics → Frequencies** to describe the 40 patients by sex and age group. Check how many have no age.

In **Graphs → Epi Curve** for `Onset` you see 39 onsets from 4 to 17 March, most from 6 to 10 March. P035 has no onset date but still counts as a patient.

### Where would a map help?

Use the table for this study. The practice files have no coordinates or boundaries.
For your own data, click **Create Maps**, then **Open data…**.

- **Where are the cases?** With latitude and longitude, cases appear at once. A numbered circle
  splits as you zoom in. Dots show only the numerator.
- **Where is the rate high?** Choose **Shaded areas**, supply a boundary file (`.shp`, `.geojson` or
  `.kml`) and give the variable naming each area. Under **Shade by** choose **Rate per population**.
  The boundary file must hold the population of each area.

Drag to move, turn the wheel to zoom and point to read a value. On a touchpad, slide two fingers to
move and pinch to zoom. **Most cases** goes to where
most cases are, **Whole map** shows them all, and **Full screen** or **F11** gives the map the
whole screen.
**Street map** needs the internet the first time. To watch the outbreak grow, choose a **Time field**
such as onset under **Map settings**, then press ▶ under the map.

**Save picture…** keeps the legend and scale for your report. **Save** keeps the map for reuse.

### Was one group more likely to fall ill?

The line list has only patients. Who ate the food and stayed well? For that you need the people
in `oswego.csv`. Reopen the program from part 2 with **Open program…** and click **Run all**.

In **Statistics → Tables**, put exposure first and outcome second. In the 2×2 table from
`TABLES VANILLA ILL`, 43 of 54 who ate vanilla fell ill, against 3 of 21 who did not.

Use the **risk ratio** here and in a cohort with known numbers at risk in both groups.
Use the **odds ratio** in a case-control study. A ratio of 1 means no difference.
Read the confidence interval before the p-value. It shows how large or small the effect
could be. For small cells, follow the advice in Output to use exact results.

### Could something else explain it?

Did chocolate protect people? Compare chocolate eaters with the others among those who ate vanilla.
Repeat for those who skipped vanilla. With **Stratify by**, the apparent protection disappears.
To check the vanilla result separately in men and women, run `TABLES VANILLA ILL STRATAVAR=SEX`.

To allow for several factors at once with a Yes/No outcome, choose **Advanced Statistics → Logistic Regression**.
In `LOGISTIC ILL = VANILLA CHOCOLATE` the outcome comes first. You compare the odds of illness
for each food while allowing for the other.

Do patients weigh less in one clinic than in another? Compare the averages, but look at the data first:
a few extreme weights can pull an average. In **Statistics → Means**, tick **Check the assumptions**, or
run `MEANS Weight Clinic CHECKS=ON`. Look at the plots before the tests. Output says how to read each one,
and what to use if an assumption looks wrong. A large p-value does not prove that it holds.

Regression has the same box. Logistic checks need a model without matching or weights. Run Cox checks
without weights. For more, see [Analysis explained](analysis-explained.md), section 8.

### Look at some people only

How many of the children at the supper fell ill? Use `SELECT` to keep those under 15.

```
SELECT AGE < 15
FREQ ILL
SELECT
```

Seven of 15. The last line, `SELECT` alone, brings everyone back. Forget it and your next table is still
about children. It is the commonest mistake in Analysis.

### Read your own command

Find the line from step 10 of the Oswego lesson in the Program area.

```
TABLES CHOCOLATE ILL STRATAVAR=VANILLA
```

Make tables (`TABLES`). Compare those who ate chocolate with those who did not (`CHOCOLATE`).
Count who fell ill (`ILL`). Do this separately for those who ate vanilla and those who did not
(`STRATAVAR=VANILLA`). For signs and conditions, see [The Epi Info language](language.html).

**An association is not a cause.** The table points to vanilla. It cannot tell you what happened in the kitchen.

**Before you go on**

- You know who is in each denominator and who is missing.
- You have cleared any unwanted selection.
- You can say what the data leave unanswered.

## 8. Report and share

What should the team do next? Lead with the decision. Give counts and rates, then say what might change your advice.

> Visit Riverside first. We saw 17 patients among 820 residents there (21 per 1,000),
> compared with 7 among 1,150 in Old Market (6 per 1,000). Hilltop comes next, with 14 per 1,000.
> We counted only people who came to the clinics. Ask in the villages who fell ill and stayed home.

### What belongs in the report?

Show who was in each group. In Oswego, **Statistics → Table 1** or `TABLE1 AGE SEX BY ILL`
describes those who fell ill and those who stayed well.

After many runs, **Bookmark** helps you find the good one again. Click it above Output and type a
name, such as *Final table*. The result then stands first under **History** until you close
Analysis. A bookmark keeps the result, not the commands.

Click **Save report…** above Output. Give a title and your name. Choose **Word** to finish the document
or **Web page** for one file to send or print.

To include your words every week, use **More → Heading** for a heading and **More → Note** for a paragraph
in the program. The first heading becomes the report title.

For the records themselves, choose **Data → Write (Export)** and **Excel file (.xlsx)**.

### How will you repeat it next week?

Click **Save as…** beside the program. Next week use **Open program…**, check the input file
and click **Run all**. Check the counts and revise the finding.

To watch the count and curve together as records come in, make a dashboard.

1. Click **Visual Dashboard**, then **Open data…** and choose the project or file.
2. Click **Add card**. Choose **Frequency**, **Epi curve** or **Table** and pick the variables.
3. Drag a card by its title to move it or by a corner to resize it.
4. To see one district, use the filter at the top. It applies to every card.
5. Click **Save** to keep the dashboard or **Save as web page** to share it.

Tick **every 30 s** to follow data entry live.

### Before you share

Leave out names and phone numbers. For columns called `NAME` and `PHONE`, run `DROP NAME PHONE`
in Analysis before export. Check the copy you will send. A dot on a map can still point to a house.

In Enter, **Share → Package for transport (.edp7)…** lets you omit fields and makes an encrypted file.
Send the password another way.

**Before you go on**

- The report gives the numbers, their limits and the next step.
- You can repeat the analysis.
- You have removed names, phone numbers and exact places, and checked that what is left does not point
  to someone. An age, a village and a date can be enough.

## 9. Move from Epi Info 7

Can you keep your files? Yes. Sieben leaves the originals unchanged. Compare record counts after import.
Keep the old program until you have done a full round of work in the new one.

| You have | Do this |
|---|---|
| A project (`.prj`, `.mdb`) to go on with | **Enter Data → Choose and import…** makes a copy to work in |
| A project you only want to analyse | **Read data…** in Analysis opens it as it is |
| A program (`.pgm`) | **Open program…**, then **Run all** |
| A dashboard (`.cvs7`) or map (`.map7`) | **More → Open dashboard…** in the Dashboard |
| A form template (`.xml`) | **Templates** in Create Forms |
| A data package (`.edp7`) | **Share → Receive a data package (.edp7)…** in Enter |

Read the message above an imported dashboard. It names missing gadgets and cards that count
differently, for example if the gadget used weights. Web surveys are left out.
In place of the old Android app, use EpiInfoSieben Collect (on trial, [section 5](#5-collect)).

**Will an old program give the same answer?** Check the order in each 2×2 table.
Sieben puts text Yes before No unless you set the order. This can reverse a risk or odds ratio.

**Where is RouteOut?** It was in the Output list. Use **Save report…** now.
`ROUTEOUT` still works in a program that writes the same file each week.

Before sending a program back, remove additions Epi Info 7 does not know. Look for **NEW** in the menus
and the table in [The Epi Info language, section 10](language.html#10-send-a-program-to-epi-info-7).

Every number is checked against CDC's code and against R.
The [list of differences](../README.md#where-results-differ-from-epi-info-7)
gives both results and the reason when Sieben differs from Epi Info 7.

## 10. When something goes wrong

| What you see | What to do |
|---|---|
| The Mac says the app cannot be opened | See [part 1](#1-install-it). **Open Anyway** appears only after you have tried to open the app. |
| Windows says it protected your PC | **More info**, then **Run anyway**. |
| A record will not save | Click the message beside **Save**. It takes you to the field. |
| The count is too small | A `SELECT` may still be on. Type `SELECT` alone and run it. |
| The count is too large | A combined file may sit among its own inputs, or a key repeats in **Relate**. Read the notes in Output. |
| Dates are wrong or count as text | Set **Display → Typing dates**, and read the file again. The note under READ says what happened. |
| A variable is not found | Check its spelling in **Variables**. After `READ`, variables you defined are gone. |
| A run takes too long | Click **Stop**. Try the command on fewer records with `SELECT`. |
| The window closed while you worked | Open it again. Enter and Analysis offer your unsaved work. |

Still stuck?
[Open an issue](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/issues).
Say what you did, what you expected and what happened. Give the version
from **Help → About**. Issues are public: never attach real patient data.

## 11. Quick reference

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

**Counts and comparisons**

| Question | Command | Menu |
|---|---|---|
| How many? | `FREQ ILL` | Statistics → Frequencies |
| Who? | `FREQ SEX AgeGroup` | Statistics → Frequencies |
| When? | `GRAPH DATEONSET GRAPHTYPE="Epi Curve" INTERVAL="1 day"` | Graphs → Epi Curve |
| Where? | `MAP …` | Maps |
| Is this group different? | `TABLES VANILLA ILL` | Statistics → Tables |
| Does it hold in men and in women? | `TABLES VANILLA ILL STRATAVAR=SEX` | Statistics → Tables, **Stratify by** |
| Which cause remains when I allow for the others? | `LOGISTIC ILL = VANILLA CHOCOLATE` | Advanced Statistics → Logistic Regression |
| What goes in the report? | `TABLE1 AGE SEX BY ILL` | Statistics → Table 1 |
| Is the average different? | `MEANS AGE ILL` | Statistics → Means, or T-Test for two groups |
| Did it change in the same people? | `TTEST Before After` | Statistics → T-Test, **The same people twice** |
| Do two numbers move together? | `CORRELATE Age Weight` | Statistics → Correlation |

**Read more**

- [Guide](../apps/launcher/src/guide.html): every tool, feature by feature
- [Command reference](commands.html): every command, with an example
- [The Epi Info language](language.html): signs, conditions and programs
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

## 12. Worked example: rows into columns, and back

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
