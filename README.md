<p align="center">
  <img src="epiinfo-rs/packaging/linux/icons/epi-info-sieben-256.png" width="128" alt="Epi Info Sieben's icon, a little egret">
</p>

<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="epiinfo-rs/docs/brand/egret-line-light.png">
    <img src="epiinfo-rs/docs/brand/egret-line-blue.png" height="46" alt="">
  </picture>
  Epi Info Sieben
</h1>

<p align="center">
  <b>Epi Info 7, rebuilt in Rust.</b> Design forms, enter records and analyse data,<br>
  offline, on Windows, macOS and Linux. Made for public-health workers.
</p>

<p align="center">
  <a href="https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest"><img src="https://img.shields.io/github/v/release/jiraiya-hh/epi-info-sieben-rust-rebuild?label=download&color=1F4F9A" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-1F4F9A" alt="Windows, macOS and Linux">
  <img src="https://img.shields.io/badge/works-offline-2E7D32" alt="Works offline">
  <a href="license.md"><img src="https://img.shields.io/badge/licence-Apache%202.0-5B6775" alt="Apache 2.0 licence"></a>
</p>

<p align="center">
  <a href="https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest"><b>Download</b></a> ·
  <a href="epiinfo-rs/packaging/macos/README.txt">Mac installation</a> ·
  <a href="epiinfo-rs/docs/manual.md"><b>User manual</b></a> ·
  <a href="https://jiraiya-hh.github.io/epi-info-sieben-rust-rebuild/guide.html">Guide</a> ·
  <a href="https://jiraiya-hh.github.io/epi-info-sieben-rust-rebuild/commands.html">Command reference</a> ·
  <a href="epiinfo-rs/docs/analysis-explained.md">Analysis explained</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="epiinfo-rs/docs/brand/start-window-dark.png">
    <img src="epiinfo-rs/docs/brand/start-window-light.png" width="640" alt="The start window: Create Forms, Enter Data, Create Maps, StatCalc, and under Analyze Data, Classic Analysis and Visual Dashboard">
  </picture>
</p>

> **Independent project — not CDC.** This is an independent rebuild. It is
> not made, endorsed, reviewed or supported by the U.S. Centers for Disease
> Control and Prevention (CDC). CDC has no connection with it and no
> responsibility for it; please do not contact CDC about it. Epi Info™ is a
> trademark of CDC, used here only to say where this work comes from. CDC's
> official Epi Info is at <https://www.cdc.gov/epiinfo>.

## What it does

- **Collect data.** Design a form, enter records, link visits to patients.
  Check code catches mistakes as they are typed.
- **Keep it safe.** Nothing typed is lost. One-click backups; records from
  several laptops brought together without duplicates.
- **Analyse.** Open Epi Info 7 projects and run their programs: counts,
  2×2 tables and attack rates, means, regression, survival, charts and maps.
- **Nutrition and StatCalc.** Growth z-scores and all eight calculators.

<table>
  <tr>
    <td align="center"><img src="epiinfo-rs/docs/form-designer.png" width="260" alt="Form Designer"><br><sub>Form Designer</sub></td>
    <td align="center"><img src="epiinfo-rs/docs/analysis-window.png" width="260" alt="Classic Analysis"><br><sub>Classic Analysis</sub></td>
    <td align="center"><img src="epiinfo-rs/docs/dashboard.png" width="260" alt="Visual Dashboard"><br><sub>Visual Dashboard</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="epiinfo-rs/docs/map-johnsnow.png" width="260" alt="John Snow's cholera map"><br><sub>Maps</sub></td>
    <td align="center"><img src="epiinfo-rs/docs/statcalc-strata.png" width="260" alt="StatCalc stratified 2 by 2 tables"><br><sub>StatCalc</sub></td>
    <td></td>
  </tr>
</table>

Every number is checked against CDC's own code and against R. Where a
result differs from Epi Info 7, the
[list of differences](epiinfo-rs/README.md#where-results-differ-from-epi-info-7)
says why.

Phones work, on trial: Android with our own app, EpiInfoSieben Collect, and
iPhones through a page in the browser on the same Wi-Fi. Surveys over the open
internet (Web Survey) are left out on purpose: this is a local, offline tool.

## Credits

- **Epi Info 7, by CDC.** Sieben rebuilds Epi Info 7 Community Edition by the
  U.S. Centers for Disease Control and Prevention (Apache License 2.0). Its
  behaviour and sample projects come from CDC's source. No CDC artwork is
  used; the Epi Info logo is a CDC trademark.
- **Icons.** The start window's icons are from [Lucide](https://lucide.dev)
  (ISC License; the code icon from Feather, MIT License).
- **The egrets.** The app icon and the one-line egret that writes "epi" were
  drawn by the owner with Gemini, Google's AI.
- **Fonts.** Selawik by Microsoft; Noto Sans and Noto Sans Myanmar by Google.
  All under the SIL Open Font License 1.1.
- **Growth references.** WHO Child Growth Standards and CDC 2000 growth
  charts, each under its own terms.
- **Checked against** R and CDC's own Epi Info 7 code.

Full terms: [NOTICE](epiinfo-rs/NOTICE).

[Release notes](epiinfo-rs/README.md) · [Feature check](epiinfo-rs/docs/feature-check.md) · [Developer guide](epiinfo-rs/DEVELOPING.md) · [How we work](epiinfo-rs/HOW_WE_WORK.md) · [Who made it](epiinfo-rs/docs/who-made-it.md)


The Rust rebuild lives in `epiinfo-rs/`. CDC’s original source is in `cdc-epi-info-7/` for reference. Its original README follows.

---

# Epi-Info-Community-Edition

**Epi Info™ for Windows Download**
https://www.cdc.gov/epiinfo/pc.html

Epi Info™ is a public domain suite of interoperable software tools designed for the global community of public health practitioners and researchers. It provides for easy data entry form and database construction, a customized data entry experience, and data analyses with epidemiologic statistics, maps, and graphs for public health professionals who may lack an information technology background.  

The collection of software tools comprising Epi Info™ Desktop equips public health professionals with a wide range of capabilities. These include the ability to: 

- **Conduct Epidemiologic Analysis:** Transform data and perform many types of statistical analyses. Create 2x2 tables and matched-pair case-control studies. Use the new Visual Dashboard feature for regression analysis. Create informative charts using robust chart building capabilities. 

- **Create Forms and Enter Data:** Quickly create questionnaires and data entry forms. Epi Info Desktop will automatically create a database on the basis of a questionnaire designed in the Form Designer module or from an existing data dictionary. Users can enter new data, modify existing data, or search for records. 

- **Generate Maps:** Construct display-quality geographic maps showing data collected using Epi Info Desktop, or display data stored in a variety of other file formats and database systems. More readily identify clusters and trends. Incorporate additional layers to show how data points are related. 

- **Design Custom Solutions:** Leverage Epi Info Desktop’s application programming interface to create custom public health informatics solutions. 

- **Seamless Integration:** Forms and data can easily be shared between Epi Info Desktop and web/cloud products: Epi Info Web Survey, Epi Info Web Analysis and Visualization, and Epi Info Cloud Data Capture as well as with Android and iOS mobile applications. 

Epi Info™ covers the four major functions needed to mitigate a disease outbreak in real time. First, clinical and historical information must be collected from individuals in the affected area as accurately and quickly as possible. This requires an interview questionnaire to systematically collect the data while ensuring the highest possible quality; the Form Designer module supports this function. The Form Designer allows the user to drag and drop different data collection widgets—such as selection menus, check boxes, and text-entry fields—onto a canvas and associate the data collected with variables stored in a database. A system of "check codes" allows the Form Designer to perform logical or mathematical tests to validate the data and disable fields rendered inapplicable by previously entered data. The forms are flexible; new questions can be added during data collection, allowing epidemiologists to pursue new leads in the dynamic environment of a public health emergency. The Enter Data module supports data entry by using the questionnaires developed in Form Designer to prompt the subject and interviewer for specific data. The systematic collection of data makes it possible for the epidemiologist to analyze those data immediately, in contrast to the unstructured interview in which notes need to be collected and interpreted after the fact. 
 

There are two analytical modules in Epi Info™, Classic Analysis and the Visual Dashboard. These offer similar tools but differ in how they are configured and how results are presented. Visual Dashboard is the newest analysis module and has the most up-to-date and user-friendly interface. It allows the user to select standard statistical tests and specialized epidemiological tools from a menu and configure them using a graphical interface. Once the input data are defined, the tool's output, typically in the form of a graph or chart, is dropped onto a canvas. This process can be repeated with as many analyses as needed, turning the canvas into an analytical "dashboard" that is updated every time new data are entered into the system. 

The Map module complements the data collection and analytical modules by allowing the user to plot location data on geographic information system (GIS) base maps or shape files. The locations of individuals can be colored or filtered based on other data such as clinical presentation or risk factors.  Maps can be zoomed in and out and overlaid with demographic data and other reference content. The ability to rapidly create views on the distribution of cases in relation to other factors allows an intuitive exploration of data that can then be used to propose testable hypotheses, shaving weeks or months off the hunt for the source of the outbreak.  This savings of time and effort can not only reduce the financial cost of mitigation efforts, but it can also reduce morbidity and mortality. 
