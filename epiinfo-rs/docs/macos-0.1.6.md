# How to install and use Epi Info Sieben on a Mac

This guide describes v0.1.6. In the current version, choose **Nutritional anthropometry** in the launcher to open its own window. The launcher uses the same StatCalc app bundle for both tools.


*A step-by-step guide for everyday users. Tested with version 0.1.6 on macOS 15 (Sequoia), Apple Silicon.*

> **Please note:** Epi Info Sieben is an **independent** rebuild of Epi Info 7. It is **not made or supported by CDC**. The official Epi Info is at https://www.cdc.gov/epiinfo. Check results that matter before relying on them.

---

## What you get

The download has **5 apps**:

| App | What it does |
|---|---|
| **Epi Info Sieben** | The start window (launcher). It has a button for every tool and lists recent projects. |
| **Epi Info Enter** | Design forms and enter data |
| **Epi Info Analysis** | Statistics: FREQ, TABLES, MEANS, GRAPH and more |
| **Epi Info Dashboard** | Charts, tables and line lists. The **Map** button opens this app in map mode. |
| **Epi Info StatCalc** | Sample size and 2×2 calculators. The **Nutrition** button opens a growth z-score screen in this app. |

So the launcher's 6 buttons (Enter, Analysis, Dashboard, Map, Nutrition, StatCalc) all come from these 4 tool apps. **Nothing is missing.**

The download contains both Apple Silicon and Intel binaries. The reported hands-on test used Apple Silicon on macOS 15.7.

---

## Step 1: Download and unzip

1. Go to the [v0.1.6 release page](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/tag/v0.1.6) and download `EpiInfoSieben-0.1.6-macos.zip`.
2. Open your **Downloads** folder and **double-click the zip**. You get a folder called **Epi Info Sieben**.

## Step 2: Move the apps into Applications

1. Open the **Epi Info Sieben** folder.
2. Select **all five apps**: click the first one, then hold **⌘ Command** and click the other four.
3. **Drag them into Applications** in the Finder sidebar.

Keep all five together in Applications. The launcher needs the other four next to it.

## Step 3: Allow the apps to open (first time only)

The apps aren't signed by Apple, so macOS blocks them the first time. **Right-click → Open no longer works on macOS 15.** Do this instead:

1. In **Applications**, double-click **Epi Info Sieben**.
   A warning appears saying the app can't be verified. Click **Done**. *(Don't click Move to Trash.)*
2. Open **System Settings → Privacy & Security**.
3. Scroll down to the **Security** section. You'll see *"Epi Info Sieben" was blocked…*. Click **Open Anyway**.
4. Enter your Mac password (or use Touch ID), then click **Open**.
5. **Repeat steps 1–4** for Enter, Analysis, Dashboard and StatCalc.

After this, the apps open normally with a double-click.

## Step 4: If the launcher buttons do nothing

In v0.1.6, macOS can run the launcher from a temporary folder where it cannot find the other four apps. Open **Enter**, **Analysis**, **Dashboard** or **StatCalc** directly from Applications. For maps, open Dashboard and add a map card. For nutrition, open StatCalc and choose **Nutritional anthropometry**.

---

## Using it

- **Start here:** open **Epi Info Sieben**. Click a tool, or pick a recent project.
- **Your files** are saved in **Documents → EpiInfo**.
- **Old Epi Info 7 projects** (`.mdb` files) open directly. In Enter, choose *Open a project* and pick the `.mdb` file.
- **Help:** the launcher has a link to a short guide that opens in your browser and works offline.
- **Keep it in the Dock:** while an app is open, right-click its Dock icon → **Options → Keep in Dock**.

## Updating to a new version

1. Quit all Epi Info apps.
2. Download and unzip the new version.
3. Drag the five new apps into **Applications** and choose **Replace**.
4. Do Step 3 again (and Step 4 if the launcher buttons stop working).

Your projects in **Documents → EpiInfo** are not affected.

## Removing it

Drag the five **Epi Info** apps from Applications to the **Trash**. Your data stays in **Documents → EpiInfo** until you delete that folder.

---

## Troubleshooting

| Problem | What to do |
|---|---|
| *"App can't be opened / can't be verified"* and only **Done** / **Move to Trash** | Follow **Step 3** (Open Anyway in Privacy & Security). |
| No **Open Anyway** button in Settings | It only appears for about an hour after you try to open the app. Double-click the app again, click Done, then check Settings again. |
| Launcher buttons do nothing | Follow **Step 4**. |
| "Map" or "Nutrition" app seems missing | They aren't separate apps. Map is part of Dashboard, Nutrition is part of StatCalc. Use the launcher buttons. |
| Something else | Open an **Issue** on the project's GitHub page. Include your macOS version (Apple menu → About This Mac), Mac type (Apple Silicon or Intel), and what you clicked. |
