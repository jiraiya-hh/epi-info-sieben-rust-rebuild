# Sending records to the base

You collect records in many places. You want them in one. This manual shows
how: first from other computers, then from phones.

The **base** is the computer that keeps all the records. The others send to it:
a clinic, a village team, a colleague at home. In Enter, everything on this
page starts from the **Share** button.

Try each way with made-up records before you use real ones.

## Choose your way

![Computers and phones send records to the base, over Wi-Fi or in a locked file](pictures/ways.svg)

| Who sends to the base | How it goes | Read |
|---|---|---|
| Computers on the **same Wi-Fi** | computer → Wi-Fi → base | [1](#1-computers-on-the-same-wi-fi) |
| Computers **far away** | computer → a file by email, messenger or USB stick → base | [2](#2-computers-far-away) |
| Phones that come back to the **same Wi-Fi** | phone → Wi-Fi → base | [3](#3-phones-on-the-same-wi-fi) |
| Phones that stay **far away** | phone → a file by messenger or email → base | [4](#4-phones-far-away) |
| Many people in the base's records all day, and someone who can look after a server | computer → server | [5](#5-a-server-at-the-base) |

The first four need no server. One team can use both: Wi-Fi in the office, a
file from the field.

## 1. Computers on the same Wi-Fi

**At the base, once**

1. Make the form in Create Forms. Open it in Enter.
2. Choose **Share → Collect with other computers…**. Under **On the same
   Wi-Fi**, click **Start receiving**. The **Receive** window opens.
3. Click **Copy the key**. Give it to the others privately. Whoever has the
   key and is on your Wi-Fi can take the form and send you records.

To receive for another project, click **Add a project…** in the Receive window.
Each project has its own key. A team that has one key cannot reach the other
projects.

**At the other computer, once**

1. Join the same Wi-Fi. In Enter, click **Get a form over this Wi-Fi…**. It is
   on the first page, and under **Share**.
2. Paste the key. Click **Connect**.
3. Choose the form. Type the name of your place, such as North village or
   Team 2. The base sees it on every record you send.
4. Click **Take the form and open it**. Enter says where your file is.

**Every day**

1. At the other computer, open your file. Enter records anywhere. No network is
   needed. Enter shows how many the base has not confirmed yet.
2. Come back to the Wi-Fi. At the base, the Receive window must be open.
3. Click **Send on this Wi-Fi**. Read the counts. Click **Back up and send**.

The records go straight from one computer to the other. They are encrypted on
the way and do not leave your network. If the two computers cannot find each
other, some routers keep guests apart: turn on one computer's hotspot, join it
with the other, and try again. If that does not help, look at
[the firewall](#when-a-firewall-keeps-the-others-out). Or send a file.

**The Receive window**

- Open the project in Enter and click **Open the Receive window**. It goes on
  with the same projects as before. You can minimise it and work in Enter.
- It says what came in, from whom, and for which project.
- **Stop** ends receiving for one project. **Start receiving** begins again,
  with the same key.
- If the key reaches the wrong hands, choose **More → New key…**. The old one
  stops working. Give the others the new one; each clicks **Paste a new key…**
  and keeps the records already entered.
- A copy of a project file has the same key. The window asks before it receives
  for both.
- The key belongs to a file in Enter's settings folder (`clinics.json`). Keep a
  private copy of it before you reinstall the base computer.

## 2. Computers far away

Three files travel. Send them any way you like: email, a messenger, a USB stick.

![The form goes to the others, the locked records come back, then the receipt goes out](pictures/files.svg)

| File | From → to | When |
|---|---|---|
| Form file (`.db`) | base → others | once, and after the form changed |
| Records (`.sieben`) | others → base | as often as you like |
| Receipt (`.sieben`) | base → others | after each file with records |

The records and the receipt are locked. Only this base can open the records,
and only that computer can open its receipt.

**At the base, once**

1. Open the form in Enter. Choose **Share → Collect with other computers…**.
2. Under **Far away**, click **Save the form file…**. Send it to everyone.
   It holds the form and no records.

**At the other computer, once**

1. Save the form file on that computer. In Enter, click **Open a received
   file…** and choose it.
2. Type the name of your place. This file is now yours: open it every day.

**To send, at the other computer**

1. Click **Make a file for the base…**. Save it.
2. Send that file to the base. Enter cannot do this for you.

**At the base**

1. Open the project in Enter. Choose **Share → Open a received file…**.
2. Read who sent it and what is in it. Click **Add to this project**.
3. Click **Save the receipt…**. Send it back.

Many files came? Choose them all in the file window: hold Ctrl (Cmd on a Mac)
and click each one. Enter shows one list: who sent each file and what is in it.
Click **Add all to this project**, then **Save all receipts…**. The name of
each receipt says where to send it. A file that cannot be opened is named in
the list, and the others are added without it.

**When the receipt comes back**

Click **Open a received file…** and choose it. Those records now count as
confirmed.

**What if**

- *A file is lost, late, or opened twice?* No harm. Each file holds every
  record the base has not confirmed yet, and the base knows each record.
- *The base has a newer form than the field?* The base still takes the records
  in. New questions stay empty. Send the form file again; there they open it
  with **Open a received file…** and keep their records.
- *A question with answers was removed at the base?* Enter names it and adds
  nothing. Put the question back, then open the file again.
- *Someone changed the same record at both places?* The base keeps its version
  and asks you. Click the line about records that need checking, compare the
  two, and choose. The next receipt takes the decision back.
- *The base computer breaks?* See [If the base computer is lost](#if-the-base-computer-is-lost).

Both ways do not work for forms with pictures, and the others cannot delete
records. For an office that uses Epi Info 7, make a package instead: **Share →
Package for transport (.edp7)…**.

### If the base computer is lost

Only the base can open the records. A form file can carry a locked spare of
the base, so that another computer can go on in its place.

**While the base still works**

1. The first time you save a form file, for computers or for phones, Enter
   shows a password of five words. You can type your own instead.
2. Write the password on paper. Keep the paper away from the base computer,
   and never send it with the form file. Sieben cannot show it again.
3. Keep a copy of the form file yourself, for example in your e-mail. The
   others have one too.

After you change the form, save the form file again and send it out. The
password stays the same. If the paper is lost, click **New password…** beside
**Save the form file…**, and send out the new form file. Older form files
still open with the old password.

**When the base is lost**

1. On another computer, open the newest form file in Enter with **Open a
   received file…**.
2. Choose **Share → Make this computer the base…**. Type the password. Choose
   where to save the project. For a form file for phones, Enter asks for the
   password as soon as you open it.
3. The new base has the forms and no records. Ask the others to send
   everything again. At a computer: **Share → Send everything again…**. On a
   phone with EpiInfoSieben Collect 0.2.2 or later: the menu, then **Send
   everything again**.
4. Open each file at the new base. A record that comes twice is kept once.

If the old base works again, do not go on with both: each would have only a
part of the records.

**What the spare cannot bring back:** records that were typed at the base
itself, changes that were made there, and records that a phone or computer no
longer has. Only a backup holds those. Keep backing up the base. If you have a
backup, start from it, and ask for everything again after that.

## 3. Phones on the same Wi-Fi

All phones scan **one code**. An Android phone uses the free app
[EpiInfoSieben Collect](https://github.com/jiraiya-hh/epi-info-sieben-collect)
(on trial): it takes the form in the morning, collects all day without a
network, and sends in the evening.

![Morning: the phone takes the form. All day: no network needed. Evening: it sends the records](pictures/day.svg)

**Morning, at the computer**

1. Open the form in Enter. Choose **Share → Collect with phones…**.
2. Choose **Same Wi-Fi**. Click **Start receiving**. A code appears.

**Morning, on each phone**

1. Join the same Wi-Fi as the computer.
2. In EpiInfoSieben Collect, press **Scan the base's code**. The form is on the
   phone.

**In the field**

Press **New record**, fill in the form and save it. The phone keeps every
record. You can close Enter and turn off the computer.

**Evening**

1. At the computer, open the form and click **Start receiving** again.
2. Join the same Wi-Fi with the phone. Press **Send**.
3. Wait for **The base has it**. If the base does not answer, the records stay
   on the phone. Try again, or send them as a file.
4. At the computer, look at the records Enter has marked. An age may be out of
   range, or an ID used twice.

### iPhone, iPad, or any browser

The browser page is on trial. Try it with made-up records first. Scan the
same code with the camera and open the link. The base supplies the form.
There is no app to install.

Fill it in, press **Send**, and wait for **The base has it**. Send each record
before you close the page: the device keeps no copy. The device must stay on the
base's Wi-Fi, and the base must be receiving.

If the base does not answer, your answers stay on the page. Press **Send**
again; the record is still saved only once.

The page cannot read the GPS. Type the two numbers, or leave them empty.

### The original ODK Collect

It still works, and needs its own code. Click **Using the original ODK
Collect?** below the code. In ODK Collect, add a project and scan it once.
Download the form, and in the evening send as usual.

### Who can read the records on the way

EpiInfoSieben Collect locks them: only the base can read them. A web page and the
original ODK Collect do not. Use your own Wi-Fi with a password, never a public
one.

## 4. Phones far away

The phone can be in another town, and nobody needs to be online at the same
time. Files travel, by any messenger or by email.

The phone needs one free app,
[EpiInfoSieben Collect](https://github.com/jiraiya-hh/epi-info-sieben-collect)
(on trial). It is new: try it with made-up records first.

| File | From → to | When |
|---|---|---|
| Form for phones (`.sieben`) | base → phone | once, and after the form changed |
| Records (`.sieben`) | phone → base | as often as you like |
| Receipt (`.sieben`) | base → phone | after each file with records |

**At the base, once**

1. Open the form in Enter. Choose **Share → Collect with phones…**.
2. Choose **Far away, with a file**.
3. Click **Save the form for phones…**. Send that file to the phones. It holds
   the form and no records.

**On the phone, once**

1. Download [sieben-collect.apk](https://github.com/jiraiya-hh/epi-info-sieben-collect/releases/download/v0.2.2/sieben-collect.apk)
   and open it. Android asks if you allow this: the app is not in a store.
2. Tap the form file from the base, or tap **Open a file from the base** in the
   app.

**Every day, on the phone**

Tap **New record**, fill in, and tap **Save** at the end. It works without a
network. **See or correct** opens a record again.

**To send, on the phone**

1. Tap **Send** and choose your messenger or email. The first time, type your
   name or place. Only the base can open the file.
2. If an answer is missing or wrong, Send says so. Correct the record, or send
   the rest. After Send, a record cannot be corrected on the phone.

**At the base**

1. Open the project in Enter. Choose **Share → Open a received file…**.
2. Read whose phone it is and how many records are new. Click **Add to this
   project**.
3. Enter names the records to look at. Click **Save the receipt…** and send it
   back.

**When the receipt comes back**

Open it on the phone, like the form. The app shows how many records the base has.

**What if**

- *A file is lost, or opened twice?* No harm. Each file holds every record the
  base has not confirmed.
- *There are many photos?* The app makes several files. Send them all.
- *The form changed?* Save the form for phones again and send it. Records on
  the phone stay. A record with an answer that has no place in the new form is
  named at the base, and waits on the phone.
- *The phone is lost?* So are the records that were not sent. Send every day.
- *Someone corrects a record after it was sent?* Correct it at the base. The
  base keeps the first version it received.

### ODK Collect with EpiInfoSieben Link

This is the older way, with two apps: **ODK Collect**, where you fill in the
form, and **EpiInfoSieben Link**, which makes the locked file. It still works. The
base does the same as above. Each app keeps its own records, so send what is on
the phone before you change to EpiInfoSieben Collect.

**Once**

1. Install ODK Collect from the app store. Open it. If it asks for a project,
   tap **Try a demo**. Your records do not go to that demo server.
2. Download `sieben-link.apk` from the
   [releases page](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest)
   and open it. Android asks if you allow this: the app is not in a store.
3. Open EpiInfoSieben Link. Tap **Open a file from the base** and choose the
   form file.

**Every day**

1. In EpiInfoSieben Link, tap **Fill in a record**. ODK Collect opens. It works
   without a network.
2. At the end of each record, tap **Finalize**. A draft is not sent.

**To send**

1. In EpiInfoSieben Link, tap **Send records to the base**. ODK Collect hands
   over the finished records.
2. Choose how to send the file. Only the base can open it.

ODK Collect now calls the records sent. That means that EpiInfoSieben Link has
them. The base has them when the receipt comes. Until then a note stays on the
phone: records still on this phone, or no receipt yet.

When the receipt comes back, open it in EpiInfoSieben Link. The app says how many
records the base has.

**Straight over the internet (on trial)**

The phone can also send straight to a computer that is receiving. In Enter,
choose **Far away, straight over the internet (on trial)**, click **Start
receiving**, and send the code to the phones, privately. On the phone, add the
code in EpiInfoSieben Link under **Other way: straight to a computer…**, and add
a project with the same code in ODK Collect. Both sides must be online at the
same time.

## 5. A server at the base

Most teams do not need this. It is for a base where many people work in the same
records all day. The base runs PostgreSQL, a free database server. Setting it up
takes someone who knows servers. Using it does not.

### Set up the base, once

1. Install PostgreSQL. Keep its administrator name and password.
2. Make the form in Create Forms, like any other project.
3. Open it in Enter. Choose **Share → Collect with other
   computers…**. Open **Many people at the same time, all day?** and click
   **Use a PostgreSQL server…**.
4. Type the administrator's name and password. Then make up a password for
   the others. Click **Set up base**.
5. Click **Save a file for others…**, then **Choose where to save…**.
6. Send a copy of that file to everyone who enters records.

The form and its records are now on the server, and the shared project is open.
Work there from now on. The old file stays as it was.

One file is enough for everyone. It holds the form and the way to the base.
If the form opens other forms, such as a household and its members, it holds
those too.
You may put the password in it too. Then nobody has to type it, but
whoever has the file can read the records at the base. Send it privately. If
you leave the password out, tell it to them another way.

All computers must reach the server: on one network, or in one Tailscale
network. PostgreSQL must be open to that network, and the window says what to
change.

The window has the lines under **Once: let the others in**, ready to copy. They
let in one login, to one database, and nobody else.

### Same Wi-Fi, or anywhere

The window asks where the others are.

| The others are | They need | The address begins |
|---|---|---|
| on the same Wi-Fi or office network | nothing more | `192.168.`, `10.` or `172.` |
| anywhere, on any internet | Tailscale, signed in to your network | `100.` |

The address on a Wi-Fi can change when the router restarts. A Tailscale address
stays.

To see the address again, open the shared project and choose **Share → Address
for others…**.

### Set up the other computer, once

1. Save the file from the base on that computer.
2. In Enter, click **Open…** and choose it.
3. Type the name of the place, such as North village or Team 2. The base
   sees it on every record you send.

That is all. No internet is needed until you send.

### Every day at the other computer

1. Open the file.
2. Enter records. Enter tells you how many are not sent yet.
3. When you have a network, click **Send to the base**.
4. Read the counts. Click **Back up and send**.

If the base is off, nothing is lost. The records wait on your computer. Send
them later.

If Enter says the form changed at the base, click **Update the local form**,
then **Back up and update**. Your records stay.

### At the base

- When others send, the computer and PostgreSQL must be on.
- If you cannot keep it on all day, set the times: click **Edit sending
  hours**. The others see them.
- Sometimes the base and someone else change the same record. Enter does not
  guess. It keeps the base's version and says how many records need checking.
  Click that line, compare the two, and choose **Keep the base's version** or
  **Use their version**.
- If you delete a household and someone then sends a new member of it, the
  member waits in the same list. Restore the household, and the member comes in
  when they send again.
- Open a record to see who sent it. The bar above the form says, for example,
  "From North: maria".
- Back up the database. Everyone now depends on it.

### What this file cannot do

It does not work for forms with pictures, and nobody can delete records in
it. Forms that are not linked need a file each.
Someone with a steady connection can do without it: give them the address from
**Share → Address for others…** and the password, to type under **Open a shared project on a server
(PostgreSQL)** in Enter.

Typing straight into the server needs a line that holds. If it drops, a record
you had not saved is lost: open the project again and type it once more. With
the file, nothing waits on the line.

## When something goes wrong

| You see | Do this |
|---|---|
| The phone cannot connect on the Wi-Fi | Check that both are on the same Wi-Fi. If they are, turn on the computer's hotspot and join that. |
| The web page does not open, or the browser warns that it is not secure | Check the Wi-Fi first. The warning is right: the records are not encrypted. On your own Wi-Fi with a password you can go on. |
| A phone says the code is **out of date** | Scan the code on the base computer again. |
| Windows asks if Enter may use the network | Allow private networks. If you clicked Cancel, or are not an administrator, see [below](#when-a-firewall-keeps-the-others-out). |
| Enter says the address is new | Scan the code again with each phone. In the original ODK Collect: **Settings → Project Management → Reconfigure with QR code**. Scan the new code. Do not add a second project. The finished records are in the first. |
| EpiInfoSieben Link says **Not found** | Check the phone's internet. Then ask the base if it is receiving. |
| Enter refuses a record from a phone | The record stays on the phone. Read the reason in Enter before you try again. |
| Enter says **The base was not found** | Keep entering records. Check that both computers are on the same Wi-Fi and the Receive window is open there. Then look at [the firewall](#when-a-firewall-keeps-the-others-out). Far away, make a file instead. |
| Enter says **This key does not open a project at the base now** | Ask the base to start receiving for your project. If it made a new key, ask for it. Click **Paste a new key…**. Your records stay. |
| Enter says a file **was locked for another project** | Open the project it was made for, then the file. Or the file was damaged on the way: ask for it again. |
| Enter says **Someone else changed this** | The field was changed here and there. Read the other answer. Save again to keep yours, or type theirs. |
| A change to the form could alter saved answers | Stop. Call the base before you send. |

### When a firewall keeps the others out

A firewall guards a computer against others on the network. At the base it can
also keep out the people who send you records. Enter cannot see this: the
Receive window says **Ready**, and the others read **The base was not found**.
The Receive window says where to look, under **If others cannot connect**.

**The base runs Windows.** The first time you receive, Windows asks if Epi Info
Sieben may use the network. Allow private networks. If somebody clicked Cancel,
Windows does not ask again. If you are not an administrator, Windows blocks the
program whatever you click. An administrator can put it right:

1. Open **Windows Security → Firewall & network protection → Allow an app
   through firewall**. Click **Change settings**.
2. Tick **Epi Info Sieben**, and **Private** beside it. If it is not in the
   list, add it with **Allow another app…**.
3. In **Settings → Network & internet**, open your Wi-Fi. Choose **Private
   network**. Do this only for a Wi-Fi you trust.

Windows remembers the folder of the program. If you unzip a new version into
another folder, it may ask again.

**The base is a Mac.** Open **System Settings → Network → Firewall →
Options…** and allow Epi Info Sieben.

**The base runs Linux.** If a firewall is on, let in the UDP port that the
Receive window names.

**The computer that sends is a Mac.** Open **System Settings → Privacy &
Security → Local Network**. Epi Info Sieben must be switched on. If it is on
already, switch it off and on again: macOS sometimes shows it as on and still
holds the program back.

**No administrator?** Use [a file](#2-computers-far-away), also on the same
Wi-Fi. It needs no permission. Phones can [send a file](#4-phones-far-away)
too.

## Five habits

1. Test with made-up records first.
2. Do not remove a question while records are still out.
3. Count. The number sent should equal the number received.
4. Do not clear a phone until you have seen its records at the base.
5. Back up the base every day.
