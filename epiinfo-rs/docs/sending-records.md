# Sending records to the base

You collect records in many places. You want them in one. This manual shows
how: first from other computers, then from phones.

The **base** is the computer that keeps all the records. The others send to it:
a clinic, a village team, a colleague at home. In Enter, everything on this
page starts from the **Share** button.

Try each way with made-up records before you use real ones.

## Choose your way

| You have | Use |
|---|---|
| Other computers, and files you can carry or email | [1. Send a file](#1-send-a-file) |
| Other computers with internet now and then | [2. Give a key](#2-give-a-key-on-trial) (on trial) |
| Android phones that come back to the office | [3. Phones on the same Wi-Fi](#3-phones-on-the-same-wi-fi) |
| Android phones that stay far away | [4. Phones from anywhere](#4-phones-from-anywhere-on-trial) (on trial) |
| Many people in the base's records all day, and someone who can look after a server | [5. A server at the base](#5-a-server-at-the-base) |

If you are not sure, start with the first. You can also send an Excel or CSV
file, as before, and combine the files at the base.

## 1. Send a file

**At the base, once**

1. Make the form in Create Forms.
2. Before you enter any records, copy the project file (it ends in `.db`) for
   each computer. All must start from this same file.

**At the other computer**

1. Open the project in Enter. Enter records. No internet is needed.
2. When it is time to send, choose **Share → Package for transport (.edp7)…**.
3. Tick what the base does not need, such as names and phone numbers.
4. Type a password twice. Click **Save package…**.
5. Send the file by email or carry it on a USB stick. Tell the base the
   password another way, by phone for example.

**At the base, each time**

1. Open the project in Enter. Choose **Share → Receive a data package
   (.edp7)…** and pick the file.
2. Type the password. Click **Open**, then **Preview**.
3. Read the counts. If they look right, click **Back up and import**.

You can send all your records every time. The base knows each record, so none
comes in twice. If you have changed an answer, yours replaces the one at the
base. If you have emptied an answer, the base keeps the old one: tell the base.

Do not change the form at one place only. If a question must change, change it
at the base after everyone has sent, and give out new copies.

## 2. Give a key (on trial)

The base gives a key. The others paste it, take the form, enter records without
a network, and send when they have one. There is no server, no account and no
VPN. The records are encrypted on the way.

This way is new. It has worked between two copies of Enter on one computer. We
have not yet tried it between two towns. Test it with made-up records first.

### At the base, once

1. Make the form in Create Forms. Open it in Enter.
2. Choose **Share → Collect with other computers…**. Click **Start
   receiving**. The **Receive** window opens.
3. Click **Copy the key**. Send it to the others privately. Whoever has the key
   can take the form and send you records.

To receive for another project, click **Add a project…** in the Receive window.
Each project has its own key. A team that has one key cannot reach the other
projects.

### At the other computer, once

1. In Enter, click **Connect to a base…**. It is on the first page, and under
   **Share**.
2. Paste the key. Click **Connect**.
3. Choose the form. Type the name of your place, such as North village or
   Team 2. The base sees it on every record you send.
4. Click **Take the form and open it**. Enter says where your file is.

The base's Receive window must be open while you do this. After that you need
no internet until you send.

### Every day at the other computer

1. Open your file in Enter. Enter records. Enter shows how many are not sent
   yet.
2. When you have internet, click **Send to the base**.
3. Read the counts. Click **Back up and send**.

If the base is off, nothing is lost. The records wait on your computer. Send
them later.

If Enter says the form changed at the base, click **Update the local form**,
then **Back up and update**. Your records stay.

### At the base, every day

- Open the Receive window: click **Receive records…** on the start page. It
  goes on with the same projects as before.
- Leave it open, or minimise it. Work in Enter as you like: open, close and
  change projects. The computer must stay awake, with internet.
- The window says what came in, from whom, and for which project.
- **Stop** ends receiving for one project. **Start receiving** begins again,
  with the same key.
- Sometimes the base and someone else change the same record. Nobody guesses.
  The base keeps its version, and the Receive window says how many records need
  checking. Click **Open in Enter**, then the line about the check. Compare the
  two, and choose **Keep the base's version** or **Use their version**.
- Open a record to see who sent it. The bar above the form says, for example,
  "From North: maria".
- If the key reaches the wrong hands, choose **More → New key…**. The old one
  stops working. Send the new one to the others; each clicks **Paste a new
  key…** and keeps the records already entered.
- A copy of a project file has the same key. The Receive window asks before it
  receives for both.
- Do not reinstall the base computer without a copy of Enter's settings folder.
  The key belongs to a file kept there (`clinics.json`). Keep the copy private.
- Back up the project. Everyone now depends on it.

It does not work for forms with pictures, and the others cannot delete records.

## 3. Phones on the same Wi-Fi

The phone takes the form in the morning, collects all day without a network,
and sends in the evening. It needs one free app: **ODK Collect**.

**Morning, at the computer**

1. Open the form in Enter. Choose **Share → Collect with phones…**.
2. Choose **Phones come back to this Wi-Fi**. Click **Start receiving**. A
   code appears.

**Morning, on each phone**

1. Join the same Wi-Fi as the computer.
2. In ODK Collect, add a project and scan the code. You do this once.
3. Download the form.

**In the field**

Fill in the form and save it. The phone keeps every record. You can close
Enter and turn off the computer.

**Evening**

1. At the computer, open the form and click **Start receiving** again.
2. Join the same Wi-Fi with the phone. Send from ODK Collect.
3. Look at the records Enter has marked. An age may be out of range, or an ID
   used twice.

The records are not encrypted on this Wi-Fi. Use your own, with a password,
never a public one.

## 4. Phones from anywhere (on trial)

The phone can be in another town. It needs two apps: **ODK Collect**, which
collects, and **EpiInfoSieben Link**, which finds your computer. There is no account
to make, and the records are encrypted on the way.

This way is new. It has worked on one phone, with a small form. We have not
yet tried it with photos. Test it with your own form first.

**At the computer**

1. Open the form in Enter. Choose **Share → Collect with phones…**.
2. Choose **Phones send from anywhere, with the helper app EpiInfoSieben Link (on
   trial)**. Click **Start receiving**.
3. Let the phone scan the code. If the phone is far away, click **Save the code
   as a picture…** and send the picture privately. Whoever has the code can
   send you records.

**On the phone, once**

1. Download `sieben-link.apk` from the
   [releases page](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest)
   and open it. Android asks if you allow this: the app is not in a store.
2. Open EpiInfoSieben Link. Tap **Photograph the code**, or **Choose a picture of the
   code**.
3. Wait until it says **Receiving**.
4. In ODK Collect, add a project with the same code. Download the form.

Both apps need the code. It is the same one.

**To send**

1. Ask the base to click **Start receiving**.
2. Turn on the phone's internet. Open EpiInfoSieben Link and wait for **Receiving**.
3. Send from ODK Collect. Then turn EpiInfoSieben Link off.

You do not scan again, even if the computer moves to another network.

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
5. Click **Save a file for others…**. Keep **They send from any network (on
   trial)**. Click **Choose where to save…**.
6. Send a copy of that file to everyone who enters records.

The form and its records are now on the server, and the shared project is open.
Work there from now on. The old file stays as it was.

One file is enough for everyone. It holds the form and the way to the base.
If the form opens other forms, such as a household and its members, it holds
those too.
You may put the password in it too. Then nobody has to type it, but
whoever has the file can read the records at the base. Send it privately. If
you leave the password out, tell it to them another way.

The others can be in any town, on any internet. There is no account to make,
and the records are encrypted on the way. This is new: try it with made-up
records first. If all computers are on one network, or in one Tailscale
network, you can choose **They are on this network or in the same Tailscale
network** instead. Then PostgreSQL must be open to that network, and the window
says what to change.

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

- When others send, the computer must be on, with internet, and the shared
  project open in Enter. **Receive from others on any network** must be
  ticked. Enter remembers the tick.
- If you cannot keep it on all day, set the times: click **Edit sending
  hours**. The others see them.
- Do not reinstall the base computer without a copy of Enter's settings folder.
  The files you sent know the base by a key kept there (`clinics.json`). If the
  key is lost, everyone needs a new file. Keep the copy private.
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
Someone with steady internet can do without it: give them the project address
and the password, to type under **Open a shared project on a server
(PostgreSQL)** in Enter.

## When something goes wrong

| You see | Do this |
|---|---|
| The phone cannot connect on the Wi-Fi | Check that both are on the same Wi-Fi. If they are, turn on the computer's hotspot and join that. |
| Windows asks if Enter may use the network | Allow private networks. |
| Enter says the address is new | On each phone, in ODK Collect: **Settings → Project Management → Reconfigure with QR code**. Scan the new code. Do not add a second project. The finished records are in the first. |
| EpiInfoSieben Link says **Not found** | Check the phone's internet. Then ask the base if it is receiving. |
| Enter refuses a record from a phone | The record stays on the phone. Read the reason in Enter before you try again. |
| Enter says **The base was not found** | Keep entering records. Check the internet. Ask the base if its Receive window is open. Then send again. |
| Enter says **This key does not open a project at the base now** | Ask the base to start receiving for your project. If it made a new key, ask for it. Click **Paste a new key…**. Your records stay. |
| The base says PostgreSQL lets others in with any password | Ask the person who looks after the server to change `trust` to `scram-sha-256` in `pg_hba.conf`. |
| Enter says **Someone else changed this** | The field was changed here and there. Read the other answer. Save again to keep yours, or type theirs. |
| A change to the form could alter saved answers | Stop. Call the base before you send. |

## Five habits

1. Test with made-up records first.
2. Do not remove a question while records are still out.
3. Count. The number sent should equal the number received.
4. Do not clear a phone until you have seen its records at the base.
5. Back up the base every day.
