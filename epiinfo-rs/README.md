# Epi Info Sieben

> **Independent project — not CDC.** This is an independent rebuild. It is
> not made, endorsed, reviewed or supported by the U.S. Centers for Disease
> Control and Prevention (CDC). Please do not contact CDC about it. Epi
> Info™ is a trademark of CDC, used here only to say where this work comes
> from. CDC's Epi Info is at <https://www.cdc.gov/epiinfo>.

Epi Info 7 with a new engine. It runs on Windows, macOS and Linux, offline.
Same forms, same files, same commands; every number checked against CDC's
own code, R and CDC's sample projects. ("Sieben" is German for seven.)

- **Download:** the [Releases](../../releases) page.
- **Learn it:** the [user manual](docs/manual.md), from the first form to the
  final report, with a real outbreak to practise on.
- **Look it up:** the [guide](https://jiraiya-hh.github.io/epi-info-sieben-rust-rebuild/guide.html)
  and the [command reference](https://jiraiya-hh.github.io/epi-info-sieben-rust-rebuild/commands.html).
  Both are also under Help, offline.
- **Check it:** [docs/feature-check.md](docs/feature-check.md), tool by tool.
- **Work on it:** [developing.md](developing.md) and
  [how-we-work.md](how-we-work.md).

## Release notes for 0.12.3

From the full test on a Windows computer, and a smoother Form Designer.

- **Questions no longer cover each other.** In the Form Designer the next
  question goes clear below the last one. On a full page it starts a new column.
- **The Form Designer moves like a drawing program.** Zoom stays at the pointer.
  Space and drag moves the page. Ctrl-drag drops a copy, Shift keeps a straight
  line, and Esc puts everything back. Delete and Ctrl+A work.
- **Full screen** (F11) shows only the page and its tools.
- **Export to Excel** writes dates as dates. They were text.
- **CSV from Excel** with letters such as é opens, and Sieben says how it read
  them.
- **Today** shows in a date box while you use it.
- **Larger text or a narrow window:** the bars go on in a second row. Buttons
  were cut off on the right.
- **Windows:** a minimised tool comes back when you choose it on the start page.
- **Shared server:** a wrong address says why, and a failed connection leaves
  nothing in the top bar.
- **Maps** open where most cases are, and say how many lie outside the view.
  A few wrong coordinates no longer leave you over the sea. **Most cases** goes
  back there, **Whole map** shows them all. **Full screen** (F11) gives the map
  the whole screen. The street map's credit no longer covers the scale.
- **On a touchpad** two fingers move the map and a pinch zooms it. Pinching now
  works on Linux too, in maps and in the Form Designer. The arrow keys move the
  map as well.
- **Bookmark** in Analysis asks for a name, such as "Final table", and lists the
  result first under History. History now says what each run did. Before, every
  run was called by its READ line.
- **Fewer buttons.** What you seldom need moved one step in. Form Designer: Tabs
  and the paper size are in Format. Analysis: Print Program and the program's
  Clear are in More. Dashboard: Open dashboard… is in More. Start page: Credits
  is in Help. Doubles are gone, and Demo project leaves once a project is open.
- **Notes on dates** in the Dashboard and Maps wait behind their number, such as
  "7 notes". They took half of a small screen.
- **Dark theme:** questions on a light group box can be read in the Form Designer.

**Tried:** all tests on Linux and Windows, and each tool's window on Windows by a
script, with pictures. Maps and Bookmark were tried by a person on Linux. **Not
tried on Windows yet:** a minimised tool coming back from the start page, and a
pinch on a touchpad. Please tell us what you see.

## Release notes for 0.12.2

Mostly for Windows, from the first test on a Windows computer.

- **Nothing to install.** The programs no longer need the Microsoft Visual C++
  Redistributable.
- **Open and Open folder** after Save report open the report and its folder.
  They opened Documents.
- **The start window** moves up when its lower edge would be off the screen.
  The tools do the same, and fill the screen of a small laptop. On a narrow
  screen the Import button on Enter's first page is no longer cut off.
- **Create Forms and Create Maps** have their own window titles.
- **Escape** closes About.
- **Bookmark** in the Output bar is a word now. Its star was not always drawn.
- **Programs from Epi Info 7:** `%` works like `MOD`. `TXTTODATE` reads a month
  written as a word, such as `Jul 4, 1976`; it gave a missing value. `HOURS`,
  `MINUTES` and `SECONDS` take two clock times of the same day.
  `MERGE` says to use `WRITE` to save the result.
  `CMD` stores a block for `CALL` to run.
  Enter check code can enable, disable, hide, show, or clear a group’s questions.
  Form After check code runs when you leave a form.
- **Long programs.** A condition can hold thousands of `AND`s and `OR`s. Brackets
  or `IF`s more than 250 deep give a message; they ended Sieben. In check code an
  `ELSE IF` list may have 250 steps; after 32 the rest was left out without a word.

**Tried on Windows by a script, with pictures:** all tests, each tool's window,
an Epi Info 7 project, and a start without the Redistributable. **Not tried
there by a person yet:** printing, the Open and Save windows, and collecting
over Wi-Fi. Please tell us what you see.

## Release notes for 0.12.1

Another computer can go on when the base is lost. Projects, forms and records
stay as they are.

- **A password for the base.** The first time you save a form file, Enter shows
  a password of five words. Write it on paper. From then on every form file, for
  computers and for phones, carries a locked spare of the base: its forms and
  its key, and no records.
- **Make this computer the base…** is new in the Share menu of a copy. With the
  password, that computer opens what the others send.
- **Send everything again…** is new beside it, and in EpiInfoSieben Collect
  0.2.2. The new base gets all records that are still on the others' computers
  and phones. A record that comes twice is kept once.
- **Open many files at once.** Choose all files the others sent. Enter shows one
  list, adds them together, and saves the receipts in one folder.
- **Map in Enter** appears only when the form asks for a latitude and a
  longitude. For other maps, use Create Maps on the start page.
- **Only the place name goes with the records.** Before, the base also saw the
  name of a computer account beside it. New project files and form files no
  longer hold the folder they were made in.
- **From the Mac test:** Return saves the name of the place, and a click beside
  the box keeps it. A new record starts at the first question. Ctrl+Cmd+F is
  full screen on a Mac.
- **"The base was not found" says more.** A firewall can keep the others out.
  The Receive window now says where to look on Windows, Mac and Linux, and the
  guide has the steps, [also without an
  administrator](docs/sending-records.md#when-a-firewall-keeps-the-others-out).
- **On a Mac** each tool has its own picture in the Dock, and macOS says why Epi
  Info Sieben asks for the local network.
- **"Records sent" is no longer cut off** after sending.
- **The key is shorter** when the base also runs Docker or a virtual machine:
  addresses that nobody else can reach are left out. Old keys still work.
- **Still make backups.** Records that were typed at the base itself are in no
  form file. [What to do when the base is lost](docs/sending-records.md#if-the-base-computer-is-lost).

**Tried on real devices:** records from a Mac and a phone far away, by file, and
from a Mac on the same Wi-Fi. **Not tried yet on two real computers:** the spare
base and Send everything again. Try them with made-up records first. A Windows
computer as the base on a Wi-Fi is not tried either.

EpiInfoSieben Link for phones is still 0.2.1.

## Release notes for 0.12.0

Check a logistic or Cox model beside its result, see why a condition keeps
everyone or nobody, and open a shared project from any computer. Projects,
forms and records stay as they are.

- **Shared project on a PostgreSQL server:** the login for others could not
  open it. PostgreSQL said "permission denied". Now it works. Sending records
  with a file was not affected.
- **Address for others…** is new in the Share menu of a shared project. Choose
  the same Wi-Fi, or anywhere with Tailscale. The window also has the lines
  that open PostgreSQL to the others, ready to copy. Each new project gets a
  login of its own.
- **Logistic and Cox regression check their assumptions** too. Tick "Check the
  assumptions, and show what to use instead", or write `CHECKS=ON`. Logistic:
  fit, straight lines, overlap and influence. Cox: whether an effect stays the
  same over time, with a plot for each variable. Both compared with R.
- **A note under Select and If** when a condition seldom means what it says:
  `Age = 10 OR 40` keeps everyone, and `Ill = "Yes"` on a Yes/No variable keeps
  nobody. The result is the same as before; the note says what to write.
- **An error shows its command** above it, on the screen and in the saved
  report. A wrong name gets the list of variables, and often "Did you mean".
- **Command windows can be moved,** to see the output behind them.
- **2 by 2 tables of text put Yes before No.** For Yes/No written as text, the
  odds ratio and risk ratio can now turn the other way round (2 instead of
  0.5). If you go on with an old program, compare its tables with your earlier
  report. True Yes/No variables stay as they were.
- **Kaplan–Meier and Cox** say so when the group is an ID, or when the weight
  is the event.
- **Linear regression** draws all six plots when a group has one record.
- **Small numbers on a graph's axis** are no longer rounded to the same number.
- **New manual: The Epi Info language,** its words and its logic, in pictures.

EpiInfoSieben Link for phones is still 0.2.1.

## Release notes for 0.11.0

Say what your codes mean once, and tables, graphs and models follow. Projects,
forms and records stay as they are.

- **The start page only picks a tool.** "Open a project…" and "Receive
  records…" are gone from it. Both are in Enter: Open, and then "Open the
  Receive window" in the project.
- **Recode lists the values** of a variable with few of them. You type a name
  beside each: 1 = Secondary, 2 = Diploma. Ages and other long lists still use
  ranges.
- **Groups keep their order.** Tables, graphs and models show the groups in the
  order of your rules, not of the alphabet. The Recode window does this for
  you. In a program, write `ORDER=ON`; programs without it work as before. A 2
  by 2 table keeps its usual order, so a risk ratio never turns around. A saved
  file keeps the names, but not the order.
- **Compare with:** Linear, Logistic and Cox regression let you choose the
  comparison group. In a program, write `(Education, REF=2)`.
- **Change type is one window** for number, text, yes/no, date and groups. It
  says how many values can be read, and which cannot, before anything changes.
  It makes a new variable unless you ask it to replace the old one.
- **Table 1 counts codes** written in brackets: `TABLE1 Age (Education)`. The
  window ticks this for numbers with 2 to 5 whole values. Untick it if the
  number is a real count.
- **A note under Table 1 and the models** asks about numbers that look like
  codes. You decide.
- **Variables menu in the order of the work:** see the variables and set their
  type, then make new ones, then tidy up.
- **`TXTTONUM`** now makes the words "nan" and "inf" missing. It read them as
  numbers before.
- **Compared with R:** the models match `factor()` and `relevel()`.

## Release notes for 0.10.0

Check what a test assumes, beside its result, and find the right test sooner. Projects, forms and
records stay as they are.

- **A new checkbox** in Means, the paired t-test and Regression: "Check the
  assumptions, and show what to use instead". In a program, write `CHECKS=ON`.
  Sieben shows the checks and the other test. You choose.
- **Means:** equal spread (Levene), normal residuals, Welch's ANOVA and
  Games–Howell pairs.
- **Paired t-test:** normal differences and the Wilcoxon signed-rank test.
- **Regression:** the six plots of R's `plot(model, which = 1:6)`, normal
  residuals, even spread, equal slopes, the records that move the result most,
  adjusted means and robust limits (HC3).
- **Statistics menu in the order of the work:** describe, then compare
  proportions, then compare means, then relate numbers. Describe is here now, not under Variables.
- **T-Test asks one question first:** two separate groups, or the same people
  twice. For two groups it writes `MEANS`, which has that t-test.
- **Correlation is new,** last in Statistics: `CORRELATE Age Weight`. Pearson
  with its interval, Spearman, and a scatter plot for two numbers.
- **Spearman's p-value corrected** in Linear Regression. With few records and no
  ties it was only approximate, and usually too small: with 5 records it could
  say 0.04 where the exact answer is 0.08. It is now the same as R's
  `cor.test()`. If you reported such a p-value, run the analysis again.
- **Regression and survival windows** ask for the whole model first, then the
  options. **Common** starts with List and Frequencies.
- **More in the ordinary output:** Cohen's d, the confidence interval of
  Pearson's r, adjusted R-squared and the smallest expected count.
- **Compared with R:** the new numbers match R's.
- **Not with weights:** the checks do not work with a weight, a regression
  without a constant or a cluster survey. Sieben says so.
- **Phones far away:** the steps in Enter now name one app, EpiInfoSieben
  Collect.

EpiInfoSieben Link for phones is still 0.2.1.

## Release notes for 0.9.0

One code for all phones on the same Wi-Fi. Projects, records and results stay as
they are.

- **One code** in Enter, under **Share → Collect with phones**, "Same Wi-Fi".
  What it opens depends on what scans it.
- **EpiInfoSieben Collect** (Android, 0.2.0 or later) takes the form from it.
  Collect all day without a network. Back on the same Wi-Fi, press **Send**, and
  the app says "The base has it". This is the main way: the phone keeps the
  records until the base has them.
- **A phone camera** opens a page. On Android it leads to the app. On an iPhone,
  an iPad or a computer it is the form itself. Send each record at once: the
  page keeps no copy on the device.
- **The original ODK Collect** still works. Its own code is behind the link
  "Using the original ODK Collect?".
- **A record sent again** is named again if its ID was changed at the base, for
  example to A1-2.
- **On trial.** The page was tried on one Android phone. The app and its scan
  were tried only on a virtual phone, and nothing on an iPhone or iPad yet.
  Start with made-up records.

EpiInfoSieben Link for phones is still 0.2.1.

## Release notes for 0.8.2

A much smaller download. The tools, forms, records, settings and results stay
as they are.

- **One program inside.** The start window, Enter, Analysis, Dashboard and
  StatCalc each carried a copy of the same parts. Now they share one. The Linux
  download goes from 94 to 36 MB, the Windows one from 80 to 32 MB, the Mac
  one from 153 to 63 MB.
- **Each tool still opens by itself.** If one closes, the others go on.
- **Windows:** open everything with `EpiInfoSieben.exe`. The folder no longer has
  `epi-enter.exe`, `epi-analysis.exe`, `epi-dashboard.exe` and
  `epi-statcalc.exe`. If you unzip over an older version, you can delete them.
- **Linux and macOS:** the short names, such as `epi-enter`, still work.
- **Pictures in the manual and the guide:** how records reach the base, a
  phone's day, how two files are linked by a key, and how rows turn into columns
  and back.
- **Please try it** on your own computer: open each of the six tools once, and
  tell us if one does not open. Version 0.8.1 stays on the Releases page.

EpiInfoSieben Link for phones is still 0.2.1.

## Release notes for 0.8.1

A correction for programs with dates typed in them. Projects, keys and the
phone app stay as they are.

- **Two date orders in one program.** With **Typing dates** set to day first,
  `SELECT Onset >= 12/01/2026 AND Onset <= 12/31/2026` read the first date as
  12 January and the second as 31 December. It counted too many records and
  said nothing. Such a program now stops and names the two dates. If you wrote
  one like it, run it again and compare the counts.
- **Output says how a date was read** when it could be day first or month
  first: *01/12/2026 is read day first: 1 Dec 2026.*
- **2026-12-01 works without quotes.** It means the same on every computer.
- **In the manual:** a stock list with one row per item, its batches and expiry
  dates side by side, and back to one row per batch (chapter 7).

EpiInfoSieben Link for phones is still 0.2.1.

## Release notes for 0.8.0

Records from people far away travel in a locked file. Projects and keys from
0.7.1 go on working; a computer that sends with a key must be on the same Wi-Fi
as the base.

- **Far away: send a file.** The base gives out a form file. The others click
  **Make a file for the base…** and send it by email, a messenger or USB stick.
  Only the base can open it. It answers with a receipt. A lost, late or repeated
  file does no harm, and records from an older form are still taken in.
- **Same Wi-Fi: send directly.** Computers now send only over the same Wi-Fi,
  with a key. The trial over the internet, also for PostgreSQL, is gone: it
  needed the free relays of another project.
- **Phones far away: also a file.** The app EpiInfoSieben Link puts the form into
  ODK Collect, takes the finished records, and makes one locked file to send by
  any messenger. The base opens it with **Open a received file…** and answers
  with a receipt.
- **A window for receiving.** **Receive records…** on the start page opens it.
  It receives for several projects at once, each with its own key, while Enter
  stays free for other work. Keys from 0.7.1 go on working on the same Wi-Fi.
- **What goes where.** The windows say who sends what to whom. The steps are in
  [Sending records to the base](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/blob/rust-rebuild/epiinfo-rs/docs/sending-records.md).
- **A correction is not undone.** If someone else changes the record on your
  screen, Enter takes in their change. If you both changed the same field, it
  asks before it saves yours.
- **The phone reminds.** ODK Collect says "sent" when EpiInfoSieben Link has a
  record. A note on the phone stays until the base's receipt is opened. The four
  steps are in the app, under **How it works**.
- **Tried on a real phone**, over the same Wi-Fi and with a file. Not yet tried
  between two computers in two towns: use made-up records first.
- **Phones need the new EpiInfoSieben Link** (0.2.1), `sieben-link.apk` below.
  Install it over the old one: the codes you added stay.

## Release notes for 0.7.1

A base no longer needs a server. Files, projects and programs from 0.7.0 work
as they are.

**Collect with other computers, with a key (on trial)**
- At the base: **Share → Collect with other computers…**, **Start receiving**,
  **Copy the key**.
- At the others: **Connect to a base…**, paste the key, take the form. They
  enter records without internet and click **Send to the base** when they have
  it.
- No PostgreSQL, no account, no VPN. The records are encrypted on the way.
- It has been tried between two copies of Enter on one computer, not yet between
  two towns. Use made-up records first. The steps are in
  [Sending records to the base](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/blob/rust-rebuild/epiinfo-rs/docs/sending-records.md).
- A PostgreSQL server still works, for many people in the same records all day.

**Exported files carry the date and time**
- `Cases_20261226_1433.xlsx`: the name Enter, Analysis, Dashboard and
  StatCalc offer for Excel files, data packages, reports and pictures. You can
  change it. A `WRITE` in an Analysis program keeps the name you gave it.

**Start window**
- **Check for updates**, in **Help → About** and in **Options**: it says that you have the newest
  one, or offers the new one. On Linux, **Update now** loads, checks and
  installs it. On Windows and Mac, download the new file as before.
- Nutritional anthropometry is now in StatCalc's list, under **Child growth**.
- **Options** is a button of its own.

**Fixed**
- In a window 1280 wide, the form jumped down a row at the first letter typed.

## Release notes for 0.7.0

Records from other places come to one base computer: from Android phones, and
from other computers that work without internet. Mistakes with grids are fixed.
Files, projects and programs from 0.6.1 work as they are.

What is marked "on trial" is new and tried only by its maker. Use made-up
records first. All the steps are in
[Sending records to the base](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/blob/rust-rebuild/epiinfo-rs/docs/sending-records.md).

**A Share button in Enter**
- Phones, other computers and data packages have a place of their own, beside
  **More**.

**Collect with phones**
- Enter → **Share → Collect with phones…** shows one code for all phones. Android
  phones with the app EpiInfoSieben Collect (on trial) take the form, collect
  without a network, and send their records straight into the open project. The
  original ODK Collect works too.
- Skips, limits, checks, calculated fields, photos and GPS go with the form. The
  window says what a phone cannot do.
- iPhones, iPads and other devices fill in the form in their browser, on the same
  Wi-Fi, with nothing to install.
- A record sent twice is saved once. An ID used twice, or an age out of range,
  is saved and shown to you.
- EpiInfoSieben Collect locks the records on the way. A web page and the original
  ODK Collect do not: use your own Wi-Fi, with a password.
- **On trial:** phones send from anywhere, encrypted, with the small helper app
  Sieben Link (`sieben-link.apk` below).

**Collect with other computers**
- Make the form in Create Forms. In Enter choose **Share → Collect with
  other computers…**, then **Save a file for others…**. They open that file, type
  the name of the place once, and enter records without a network.
- **Send to the server** sends only the answers. The base needs PostgreSQL.
- **On trial:** they can send from any network, encrypted, with no account.
- The file holds linked forms (a household and its members) and grids. It does
  not work for forms with pictures.
- If the base and someone else change the same record, the base sees both and
  decides.
- Enter shows who sent a record: the place or the phone.
- The server part of Create Forms is gone; sharing starts in Enter.

**Fixed: grids**
- A record saved again and sent again in a data package had its grid rows twice
  at the receiver. Rows doubled before stay doubled: look at records you
  received more than once.
- Changing the heading of a grid column could lose its answers, and with
  headings that are not in Latin letters, another order could put answers under
  the wrong heading. Columns now keep their answers, and one that holds answers
  cannot be removed.
- Merging two projects left out a whole grid when one column was different.
- A tab or a line break in a cell became a space when another answer was saved.

**Fixed: other**
- On a PostgreSQL server, deleting a record for good failed when it had linked
  records.
- "inf" and "NaN" were taken as numbers.

**Dashboards from Epi Info 7 (.cvs7)**
- Logistic regression, linear regression, aberration detection, area and scatter
  gadgets now come over as cards.
- When a card cannot do what the gadget did, the message after opening says so:
  a weight, a split (strata), a second axis, other confidence limits, or another
  number of standard deviations. Before, these were dropped without a word, so a
  weighted frequency could show other numbers than Epi Info 7.
- A regression that is weighted, matched, without intercept or log-binomial is
  left out with the reason, because the card would fit another model.

## Release notes for 0.6.1

A small version: the Dashboard and maps now take headings as real files have
them. Files, projects and programs from 0.6.0 work as they are.

**Fixed**
- Dashboard and Create Maps stopped with an error on any heading that has a
  space, a sign or two lines in one cell, such as `GPS Lat` or `Weight [kg]`.
  They work now, on every card. No earlier result was wrong: the card did not
  run.
- A heading on two lines in one cell becomes one line: `GPS Lat`.
- Create Maps finds pairs such as `GPS Lat` and `GPS Long` by itself.

**New**
- The start window can tell you when a new version is out. It asks you first,
  looks once a day, sends nothing about you or your data, and never installs
  anything by itself. Change your answer in **Tools → Options**.

## Release notes for 0.6.0

A real map: it fills the window, and you can move it, zoom it and point at
places. Files, projects and programs from 0.5.0 work as they are.

**New in Create Maps**
- The map fills the window. Drag to move it, turn the wheel to zoom. A circle
  with a number is that many cases, and it splits as you go closer.
- Open your data and the cases are there: latitude and longitude are found by
  their usual names. You see them in **Map settings** and can change them.
- Point at a case or an area to read it.
- **Street map** follows the part you look at. It needs the internet the first
  time; the map site then sees which area you look at.
- **Save picture…** keeps the map as you see it, with its legend and a scale
  bar, for a report.
- With a **Time field**, ▶ plays the cases by date and the map stays in place.
- A saved map, or an Epi Info 7 `.map7`, opens this way. Each map card on a
  dashboard has a **Big map** button.

**Changed**
- Pointing at a shaded area shows its name and value in Dashboard and Analysis
  too.
- When cases cover only a small part of the areas under them, such as one
  district on the world map, the map shows the cases' own part.

**Help**
- The manual tells how to move, zoom and save a map.

## Release notes for 0.5.0

Save your results as a report to finish in Word, and lose no work in Dashboard.
Files, projects and programs from 0.4.0 work as they are.

**New in Analysis**
- **Save report…** above Output replaces Save as web page. Give a
  title, subtitle, author and date, and save as Word, a web page or Markdown.
  The Word document has frequency tables and Table 1 as tables, graphs as
  pictures, and other results lined up as on screen. Finish it in Word.
- **Note** takes whole paragraphs, so your own text can stay in the program and
  come back in next week's report.
- **Choose…** for the file in Run another program.
- The **More** menu is shorter, and a few words say what each command does. Save
  output to a file (ROUTEOUT, CLOSEOUT) and Stop the program (QUIT) are no
  longer in it: use **Save report…** and **Run selection**. Programs with
  these commands run as before.

**Fixed**
- Deleting a record together with its related records: when one form is linked
  from two others (visits of a household and visits of its members), the
  records of the second link were counted in the question but stayed behind.
- Analysis says so when it cannot keep a recovery copy of your program.
- Dashboard asks before unsaved cards are lost, on Windows and Linux as on a
  Mac: when you close it, and when you open another dashboard in its place.
- The first **Save** of a new dashboard asks where to keep it. Before, it wrote
  over `dashboard.pgm` in `Documents/EpiInfo` without asking.

## Release notes for 0.4.0

Look around in your data, and clean the messiest files with less typing.
Files, projects and programs from 0.3.1 work as they are, but read the next
lines.

**Can change results**
- `CLEANDATE` reads dates it left missing before: October 06, 1989 and
  6 October 1989. If a program of yours cleans such dates, it now has more of
  them; compare the counts once.
- `CLEANTEXT`: when two spellings are equally frequent, it takes New John, not
  NEW JOHN or new john. Before, it took the first one.

**Look at the data**
- **View data**, beside the name of the open file: the records in your browser,
  to sort, filter and search, like `View()` in R. It shows the records and
  variables in use now, changes nothing, needs no internet, and the page is
  deleted when Analysis closes.
- A wide `LIST` that started near the bottom of Output was only two rows high;
  its box is now as high as the Output pane.

**Clean dates**
- Dates with a two-digit year (09-28-93) are read when you tick the box and
  check the years they can mean: with 1927 to 2026, 93 is 1993 and 26 is 2026
  (`FIRSTYEAR=1927`). Without the box they stay missing, and Output says how
  many there are.
- A birth date can be checked beside a registration date: untick **At most**.
- Records whose dates disagree are listed before those with a date missing.

**Clean text**
- An optional **Standard list**: a CSV or Excel file with the right names, such
  as all villages. Names that are not in it come first, with up to three close
  names to click. Nothing changes without a click, and the program keeps your
  corrections, so it runs without the list. For codes, such as ZIP or
  laboratory codes, it shows what is not in the list but suggests nothing:
  another number is another code.
- It no longer suggests North Hill for South Hill.

**Trim and capitals**, new under Clean
- Takes away extra spaces, and writes capitals one way (NORTH HILL, north hill
  or North Hill), in several variables at once. It shows how many records will
  change in each before you choose.
- Two new functions: `PROPERCASE(Village)`, and `REPLACE(text, "old", "new")`
  for a slip that repeats in many records, such as `REPLACE(Email, ",", ".")`.

**Epidemic curves**
- A curve by month names every bar: Jan, Feb, or J F M where the bars are thin,
  with the year once below.
- A long weekly curve shows epi week numbers with the year below, when its weeks
  start on Monday (WHO) or Sunday (CDC). Other weeks have no epi week number, so
  they keep their dates. The axis title says which day the weeks start on,
  because the two systems can give one date different week numbers.
- Point at a bar in Analysis or the Dashboard to see its date and count.

**Fixed on Ubuntu**
- With Ubuntu's own Firefox or Chromium, Print, the Help pages and the form
  preview could not be opened. They now go where that browser can read them.

## Release notes for 0.3.1

Simpler menus and small fixes. Files, projects and programs from 0.3.0 work
as they are, and no calculation has changed.

**Simpler menus in Analysis**
- A **Common** menu comes first, with the twelve commands most work needs, in
  the order of the work: Clean text, Clean dates, Define, Assign, Recode,
  Select, List, Frequencies, Tables, Means, Epi Curve and Write.
- Relate and Merge keep their Epi Info 7 names, with a short hint beside them:
  add columns, add or update records.
- Table 1 is now under Statistics and Reshape under Data. The Output
  commands (Heading, Note, Save output to a file), Hide, Unhide and Undefine
  are under More.
- Round is now a box in Assign. Change type reads text as numbers; for dates
  there is Clean dates. Every command works as before when typed, so old
  programs run unchanged.

**Files with a title above the table**
- Relate and Merge take `HEADER=5` too, and their dialogs have the box
  **Headings are in row**. Without it, an error names the likely row.
- The Dashboard shows the same box, but only when a CSV or Excel file seems to
  have a title above the table. It offers the row; you decide.

**Output**
- MEANS shows the minimum, quartiles, maximum and mode with at most 4
  decimals (0.4167, not 0.4166666666666667). The values are not changed, and
  OUTTABLE keeps every digit. Very small values keep 4 digits, in DESCRIBE too.

## Release notes for 0.3.0

A line list as it comes from the field can now be cleaned from the menus,
step by step. The manual has a 15-minute lesson with a practice file. Files,
projects and programs from 0.2.4 work as they are, but read the next lines.

**Can change results**
- Records left out with DELETE or SELECT stay out after RELATE and MERGE, as
  in Epi Info 7. Before, both commands brought all records back without
  saying so. **If a program of yours uses DELETE or SELECT before RELATE or
  MERGE, run it again and compare the counts.** SORT also stays after RELATE.
- When a CSV or Excel file used the same heading twice, every column with
  that heading showed the first one's values. Each now has its own name
  (Type, Type_2), and the output says so.
- Combine files leaves out totals (Total, Subtotal, or an unnamed sum) and
  remarks under the table, and names each one in the output. Before, a total
  could be read as one more record, which counted its cases twice. Reading
  one file keeps every row, but warns when a record looks like a total and
  says how to leave it out.

**Cleaning**
- Read data finds the heading row when a title or a legend is above the
  table, and you can change it. The command is `READ {file} HEADER=5`. READ
  alone never leaves rows out; it only suggests the row.
- Clean names can write PatientLastName, as the Epi Info 7 guide advises, or
  patient_last_name, as in R and REDCap. `CLEANNAMES` alone works as before.
- **Clean → Clean text** shows each word of a column with its number of
  records. Capitals and spaces are made the same for you; type a correction
  beside a wrong word, or accept a look-alike. It writes `CLEANTEXT`.
- **Clean → Clean dates** reads typed dates and Excel day numbers, also mixed
  in one column. It can check each date beside a later one (onset and visit)
  and lists the records that do not fit, such as day and month swapped. It
  writes `CLEANDATE`, and takes the place of Convert Excel dates.
- **Clean → Change a value** corrects one value of one record. You choose the
  record by its ID, see the value now and type the new one; it writes the IF
  for you, with a note of the old value. Without an ID it can number the
  records.
- Clean ages counts only the records in use, and proposes a name (AgeYears).

**Joining files**
- RELATE lists each name without a match once, with its number of records and
  the most frequent first. It also lists the names in the other file that no
  record uses, so a different spelling is easy to find.
- `RELATE ... ONCE` links each record once when the other file repeats a key,
  and leaves out the fields that differ. `FOUND=Covered` adds a Yes/No
  variable for who was found. Both are in the Relate window.

**Output and the rest**
- Output opens at the new result: after Insert & Run, after Run selection,
  and after Run all when a line was added or changed. If a command fails,
  it opens at the error.
- MEANS takes fewer lines on the screen: the mean on one, the median on the
  next, then the total, the variance and the normality test.
- A wide result (LIST of many columns) slides to the right without jumping
  back, and can be dragged with the mouse.
- The offline manual has the new Oswego lesson.
- `TRIM()` removes spaces at both ends of a text and repeated spaces inside.
- Weekly epi curves can start on Monday (WHO) or Sunday (CDC): choose it in
  the dialog, or add `STARTFROM="Monday"`. Without it, weeks still start on
  the day of the first record, as in Epi Info 7, and the output now says so.
  A STARTFROM that cannot be read is now an error.
- The number of records above the Fields list leaves out deleted records.

## Release notes for 0.2.4

A small version, but update if you use MATCH. Files, projects and programs
from 0.2.3 work as they are.

- MATCH no longer prints a meaningless, enormous odds ratio when the matched
  sets all point one way. It says that it cannot be calculated.
- Statistics > Tables takes several exposures: tick the foods, pick the
  outcome, and the last table compares their attack rates.
- TABLES shows the plain table of counts first. Row and column percents
  stand below it, no longer between the rows.
- FREQ and MEANS show the 95% limits on the line of the value they belong to.
- Stratified TABLES says when a zero cell leaves no ratio. SUMMARIZE shows
  averages with 4 decimals and keeps the full value in the data.
- Credits name Gemini, Google's AI, with which the egret icon and the
  one-line egret were drawn.

## Release notes for 0.2.3

A small version: fixes, and a clean-up of the code inside. Files, projects
and programs from 0.2.2 work as they are.

- The user manual is under Help in every program, and in the start window.
- Small p-values in the attack-rate table are written as everywhere else
  (1.45e-11), not 0.0000.
- A date plus a number far too large (a phone number, say) is missing, not a
  wrong date.
- Errors that used to pass in silence are now said. The ones that mattered:
  adding a template no longer replaces the form's check code when that code
  cannot be read; a field is not deleted when its data cannot be counted;
  printing all records and ROUTEOUT stop instead of leaving something out;
  the Dashboard stops if its filter cannot be restored.
- The Credits link works.

## Release notes for 0.2.2

Fixes from the Mac test of 0.2.1, and Excel output without typing.

**Dates in files (can change results)**
- Dates written 05/02/2026 in CSV files, and typed as text in Excel, were
  always read month first. They now follow Display > Typing dates (day first
  until you choose otherwise). If one date in the column works only one way,
  such as 25/12/2026, the whole column is read that way; before, it stayed
  text. The output says how the dates were read whenever there is doubt.
- **If you read such files with an earlier version, please run those
  programs again.** Real Excel dates, 2026-02-05, Epi Info projects and
  Access files were never affected.
- Check code still reads `DOB < 01/05/1998` month first, as CDC's forms are
  written. The Check Code window now points such dates out and says what to
  write instead.
- A column of dates that has to stay text now says why: one date that does
  not exist (31/02/2026), dates written 05.02.2026 or 05-02-2026, or years
  with two digits.
- The same rule holds for combining and merging files (each file is judged
  by itself), `Onset >= "05/02/2026"`, questions a program asks, Find and
  the Earliest/Latest limits in Form Designer, and dates in StatCalc.

**Analysis**
- `IF` says how many records with a missing value went to ELSE, as they do
  in Epi Info 7. `TXTTODATE` names text that is not a real date.
- Combining workbooks says when a workbook has more sheets, and when one of
  the files looks like an earlier combined result.
- `Mo = MONTH(Onset)` works without the word ASSIGN, as in Epi Info 7.
- **Write (Export)** saves an Excel file (.xlsx) as well as CSV and a
  database table; dates are written as real Excel dates.
- **Combine files** stays on the screen with 100 files. If a program saves
  its result among the files it combines, it says so, and the next run
  stops instead of counting the records twice.
- `REGRESS` and `LOGISTIC` with a predictor that differs in every record
  (an ID, a cost) took minutes on 1 million records and could not be
  stopped; now seconds. Above 20,000 records the Spearman bootstrap
  interval is left out, and the output says so.
- **Don't save** on closing really discards the program.
- Output has a **Graph size** menu. `DISPLAY DBVARIABLES` rounds its first
  values; the Change type preview follows your date order.

**Forms**
- A project imported from Epi Info 7 (.mdb) takes new forms, pages and
  fields. A form left half made by 0.2.1 is repaired when you open it.
- Earliest/Latest limits written 01-15-2011, as Epi Info 7 saves them, are
  understood and kept to.
- With Properties open, one click on a question shows that question.
- The page no longer covers part of Properties in a small window or with
  larger text, nor Help the "Design form" button: what does not fit takes a
  second row.
- A duplicated question lands in free space, clear of pictures too. A long question wraps beside
  its answer box instead of running behind the box above.
- In Enter, the reason beside a wrong value ("Not a real date…") no longer
  covers the next question when there is room elsewhere.

**All apps**
- Start window: the tiles keep their descriptions with larger text, Tab
  starts at the first tile, and a tool already open is asked to come to
  the front.
- Mac: a menu bar with File and Window; About, Hide and Quit say Epi Info
  Sieben. A start window in full screen can be left with the green button.
- Dashboard: the saved web page shows the data file's name, not its folder.
- StatCalc: 2x2 results are no longer cut off in a narrow window.

## Release notes for 0.2.1

Easier to see and easier to use: every Analysis command has a dialog, the
apps carry the Sieben name, and messy field data (Excel dates, ages written
as text) cleans in a few clicks.

**Analysis**
- The command tree is now a row of menus above Output, led by **Read
  data…** (Ctrl+O). Groups keep the Epi Info 7 names; Sieben's additions
  sit after them, with two new groups, **Clean** and **Maps**. Table 1 is
  under Output. NEW marks only commands Epi Info 7 does not have.
- Every menu item opens a dialog (Define, Assign, Recode, If, Keep, Drop,
  Rename, Describe, Delete, Reshape, Table 1, Match, the maps, Nearest,
  clusters…) and writes the same command into the program.
- **Change type** reads a text column as dates or numbers, with a preview;
  Excel day numbers (45514) mixed with typed dates are handled.
- **Clean ages** (`CLEANAGE`): "8 MONTH", "1yr, 3months", "18/12",
  "Miezi 8", "၈ လ" become years (or months). Unclear values are not
  guessed: they are listed.
- Dates like Excel's 18-Dec-17 read as dates; `TXTTODATE` and written
  dates in SELECT/IF (31/01/2025) follow your date order (day first).
- Output: a heading per command, **Jump to**, each run opens at its first
  result; wide results (LIST of many columns) scroll in their own box.
- The question shows beside each variable name (`Q3Sex  Sex`) in the
  Fields list and the pickers; the list and the Program area fold away.
- **Open program…** is for saved programs; a data file chosen there opens
  with Read data. Frequencies, Tables and Means fold weight and survey
  options under More options.

**All apps**
- The egret and "Epi Info Sieben" in every title bar. The start window has
  even spacing, one left edge per tile and keyboard focus (Tab, Enter).
- Enter opens forms at their designed size (Ctrl +/- zoom, Ctrl 0 back);
  beside Save: "Saved", "Not saved yet" or "Not saved: fix Date".
- Designer: **+ Add field** in the toolbar; field names and types in full.
- Dashboard: Help/Tools/Display on the right like the other apps, two
  toolbar rows, **Epi curve** in Add card, Edit on each card, wide tables
  scroll; it says where it saved and how to open an Analysis program.
- StatCalc: inputs left, results right; follows the Display theme.

**Fixed**
- TABLES on a large table with many categories (26 weeks x 7 values,
  4,000 people) could use all memory and close the app.
- `TXTTODATE` read 1/12/2024 as 12 January on a day-first computer.

## What's in it

The start window and all four tools share one program. On Windows,
use `EpiInfoSieben.exe` in place of `epi-info` in the commands below.

**The start window** (`epi-info`): a button for each tool, and Help,
offline. You open projects inside the tools, and each keeps its recent files.

**Enter and the Form Designer** (`epi-info epi-enter`)

- Type the question and the field name follows. Every Epi Info field type.
- Rules: show only if, calculate, check, starts as. Forms made in Epi Info
  7 run their own check code; only GEOCODE (an online service) is left out.
- Templates, forms from a spreadsheet, group boxes, a data dictionary, and
  a blank form to print for paper collection.
- Find records as Epi Info does (`Smith OR Doe`, `*heart*`, `<10`).
- Back up, bring in records from another laptop, export to Excel.
- Nothing typed is lost: if Enter stops, it offers the record back.
- Projects are one SQLite file, or a PostgreSQL server for several people.
  Epi Info 7 `.mdb`, `.accdb` and `.prj` projects import directly.
- Epi Info 7 data packages (.edp7) go both ways, encrypted, with chosen
  fields left out.

**Analysis** (`epi-info epi-analysis`, and `epi` on the command line)

- Epi Info's command language, with a dialog for each command.
- FREQ, TABLES (with an attack-rate table), MEANS, LOGISTIC, REGRESS,
  KMSURVIVAL, COXPH, MATCH, complex samples, weights.
- GRAPH and MAP. Results save as one web page.
- [Coming from R](docs/coming-from-r.md) pairs Analysis commands with R functions and shows how to join two files. [Web page](https://jiraiya-hh.github.io/epi-info-sieben-rust-rebuild/coming-from-r.html).

**Dashboard** (`epi-info epi-dashboard`): cards for frequencies, tables, means,
charts, maps, line lists and regression, refreshing as data come in;
recodes such as age groups; growth charts.

**StatCalc** (`epi-info epi-statcalc`): all eight statistics calculators, and
nutritional anthropometry: z-scores and percentiles of one child by WHO 2006,
WHO 2007, CDC 2000 or NCHS.

Left out on purpose, since this is a local, offline tool: web surveys
over the internet (phones use EpiInfoSieben Collect, or a page on the same
Wi-Fi); server databases other than PostgreSQL (read REDCap's CSV
export); writing Access files (they are read; new data goes to SQLite,
CSV or Excel); Windows DLL calls.

**Languages.** Tools → Options → Language shows Sieben in English,
Español, Français or Português. Where Epi Info 7 has its own wording, Sieben
uses it. The rest, about 60% of the newer text (marked `review` in
`crates/epi-ui/assets/lang/*.csv`), is our own wording and has not been
checked by a native speaker; the project cannot arrange that review.
Corrections are welcome.

## Pictures

Analysis running a program on CDC's Oswego outbreak:

![Analysis window](docs/analysis-window.png)

The Dashboard:

![Dashboard](docs/dashboard.png)

John Snow's cholera deaths, Soho 1854, on a street map:

![John Snow map](docs/map-johnsnow.png)

Uninsured share by county, Maryland:

![Dashboard map](docs/dashboard-map.png)

A form laid out like paper, and a Grid field:

![Enter layout](docs/enter-layout.png)

![Grid](docs/enter-grid.png)

Enter and the Form Designer, on the demo form:

![Enter window](docs/enter-window.png)

![Form Designer](docs/form-designer.png)

StatCalc:

![StatCalc, Tables (2 x 2)](docs/statcalc.png)

The windows use Selawik (Microsoft's open-source font with Segoe UI's look, SIL Open Font License), with Noto Sans for signs Selawik lacks and Noto Sans Myanmar for Burmese; all three are bundled. Additional scripts use system fonts where available.

Earlier font sample:

![Font check](docs/statcalc-fonts.png)

## How results are checked

CDC's own C# and VB.NET run on the same inputs as the Rust, often hundreds of
cases per function. R checks them independently. Python makes the inputs and
breaks ties by brute force. CDC's sample projects check them on real data:
Oswego, LEUKEM2, Addicts, Smoke, H1N1, Hansen's disease, John Snow and more.

Old `.mdb` and `.accdb` files are read by [jetdb](https://crates.io/crates/jetdb), in pure
Rust. On all 19 CDC sample projects it matches mdbtools on 670 tables and
60,578 rows. In the few places they differ, jetdb keeps the original
value: GUIDs, dates before 1900 and very long text.

### Where results differ from Epi Info 7

Epi Info 7 is the reference for this work. In a few places the Rust gives a
slightly different number, usually because it uses a newer or exact method
where Epi Info uses an approximation. Each difference was checked with R and
is listed below. Conventions are shown both ways in the output where both
methods are legitimate; bugs show only the corrected number.

| What | Epi Info 7 | Sieben | R | Kind | Why |
|---|---|---|---|---|---|
| CDC weight-for-length, boy 85 cm 14 kg | −1.011765 SD (15.58%) | +2.001587 SD (97.73%) | +2.001587 SD (97.73%) | bug | Looks up 14 in the length column instead of scoring the published LMS at 85 cm. |
| WHO weight-for-standing-height, 180 d 65 cm | rejects (0–60 cm check) | −0.46 SD | −0.46 SD | bug | The Enter wrapper checks the length range 0–60 cm, so it rejects a valid standing height. |
| Nutrition sample, 73-month BMI 15.8448812 | BMIZ 0.34 → BMIP 63.31 | 0.336277 SD → 63.17 | pnorm → 63.17 | precision | The form rounds the z-score to 0.34 before computing the percentile. |
| Chi-square p below ~1e-7, 100/50/50/100 | 0 | 7.764e-9 | 7.764e-9 | precision | PfromX2 loses digits for small p and returns 0; Sieben and R keep the value. |
| Fisher exact M×N, 5/2/1 · 1/4/6 · 2/2/3 | 0.17403 | 0.17696 | 0.17696 | bug | CDC's FEXACT translation gives a different p on 22 of 161 tables (max 0.045); Sieben matches R's `fisher.test`, and simulates (labelled) when the table is too large. |
| Matched pairs, 30 vs 10 | mid-p 0.00145 | shows 0.00145 and 0.00222 | exact 0.00222 | convention | Epi Info reports the two-sided mid-p, R's `binom.test` the exact p; Sieben shows both. |
| Matched pairs empty cell, 0 vs 3 | OR 0.1429 (adds 0.5) | OR 0 | OR 0 | convention | Epi Info adds 0.5 to both discordant cells; Sieben and R keep 0 and infinite. |
| Conditional logistic, >1 case per set | — | OR 2.1245 | OR 2.1245 | bug | No CDC fixture; Epi Info divides the likelihood by the sum over single records (the 1:M form), which holds only for one case per set. |
| NOINTERCEPT categorical, G = a/b/c | — | a −1.0986, b 0, c 1.0986 | a −1.0986, b 0, c 1.0986 | convention | No CDC fixture; Epi Info keeps a reference level, Sieben uses R's cell-means coding. |
| Poisson/binomial large counts, x=160 λ=138.599 | ±Infinity | 0.0403044 | 0.0403044 | bug | CDC's poipdf sums λ^j e^(−λ)/j! term by term and overflows; Sieben and R use the incomplete gamma function. |
| Sample sizes, StatCalc defaults 99.99% | 1512 | 1511 | 1511 | precision | CDC's z is a slightly-off A&S approximation at 97/99/99.99%; Sieben uses the exact quantile. |
| Stratified tables, 9 rows 1 missing stratum | 9 rows ("NULL") | 8 rows | 8 rows | convention | Epi Info keeps a missing stratum as "NULL"; Sieben and R leave those records out. The corrected MH chi-square follows R. |
| Confidence levels other than 90/95/99%, 97% | negative z | z = 2.1701 | z = 2.1701 | bug | For other levels CDC's fallback `ZFROMP(P)` returns a one-sided negative value; Sieben keeps 1.64/1.96/2.58 for 90/95/99% and uses the exact quantile otherwise. |
| Value labels in FREQ, Sex | 1: 672, 2: 487 | Male: 672, Female: 487 | — | convention | Sieben shows the code table's labels; Epi Info shows codes (`--codes`); R has no label concept. |

Checked against R throughout: LOGISTIC (`glm`), REGRESS (`lm`), KMSURVIVAL
(`survfit`, `survdiff`), COXPH (`coxph`, Breslow ties as Epi Info), complex
samples (`survey`), weights, MATCH (`clogit`, `mantelhaen.test`).

Kept to match Epi Info: 1.64, 1.96 and 2.58 for 90, 95 and 99%, and 1.96 for
the risk-difference interval.

Added here: COXPH with STRATAVAR fits a stratified model, COXPH time
functions (`AGE :LN(STIME):`) fit the extended Cox model (checked against R
`coxph(tt = )`), and MATCH and MAP run as commands.

Not planned, because Epi Info 7 does not have them either: Tukey pairwise
comparisons after MEANS, and one overall test for a categorical term in
REGRESS (compare two models instead). Use R for these.

## Licence

Our Rust code is available under **either** the MIT licence
([LICENSE-MIT](LICENSE-MIT)) **or** Apache-2.0 ([LICENSE](LICENSE)), at your
choice — the usual practice for Rust projects. Copyright:
[Hein Htet Linn Nyan](https://www.linkedin.com/in/hein-htet-linn-nyan) and the Epi Info Sieben contributors. Parts that come from CDC's Epi Info 7 stay under Apache-2.0:
CDC's original code in `cdc-epi-info-7/` and the NCHS 1977/78 tables taken
from its source. [NOTICE](NOTICE) says where the work comes from and that it
is independent of CDC.


The growth tables keep their own terms. CDC 2000 is public domain,
credited to CDC/NCHS. The WHO tables are © WHO, used under WHO's terms
for non-commercial public-health purposes. WHO does not endorse Sieben.
Apache-2.0 does not cover these tables. Commercial redistributors must
check WHO's terms or remove them. Each download includes WHO-NOTICE.txt
and CDC-2000-NOTICE.txt.
