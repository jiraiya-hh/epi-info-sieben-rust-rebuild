# AnthStat design

> **Kept as a record.** This is the design of 2 December 2026, built since.
> In the program: StatCalc → **Nutritional anthropometry**, the nutrition form,
> and the Dashboard's growth chart.

Epi Info Sieben is an independent Rust rebuild. CDC has not made, reviewed or endorsed it.

Start with one visit and three WHO child growth scores. The WHO 2006, WHO 2007 and CDC 2000 tables ship inside the download, unmodified, each with its own notice (see below). Everything works offline. A saved calculation names its reference and version.

## What Epi Info 7 does

Chapter 11's calculator is the **Nutrition project in Enter**. A child has one Nutrition record and can have many PatientVisits records. “Enter Measurement Data” opens that child's visits. Enter the visit date, sex and measurements to see BMI, z-scores and percentiles in the form. Visual Dashboard plots a child's measurements across visits against reference curves. The user chooses the reference, indicator, child ID and data columns. AnthStat itself builds as a library. A stand-alone quick calculator in Sieben would be an addition. See the [CDC guide, pp. 11-1–11-13](https://stacks.cdc.gov/view/cdc/40256/cdc_40256_DS1.pdf). Source paths below start at `cdc-epi-info-7/`, revision `13cb8993`: `AnthStat/AnthStat.csproj:9`, `EpiDashboard/DashboardControl.xaml.cs:810–1076`.

| Reference | Scores in Enter's ZSCORE function |
|---|---|
| WHO Child Growth Standards, birth to 5 | Weight, length/height, BMI and head circumference for age. Weight for length or height. Subscapular and triceps skinfolds for age from 3 months. The MUAC (mid-upper arm circumference) branch returns missing. Dashboard has an arm chart. AnthStat also contains separate 1997 MUAC regressions for age and height. |
| WHO Growth Reference 2007, 5–19 | Height and BMI for age. Weight for age ends at 10 years. Enter accepts 60–228 months for height/BMI and 61–120 for weight. |
| CDC 2000 | Infant length, weight and head circumference for age, and weight for recumbent length. Older children have stature, weight and BMI for age, and weight for stature within the table's height range. Weight spans birth to 20 years, BMI starts at 24 months. |
| Legacy NCHS 1977, also called CDC/WHO 1978 | Length, height and weight for age, and weight for length or height. Available in StatCalc, Enter and Analysis. |

See `Epi.Core.EnterInterpreter/Rules/Functions/Rule_ZSCORE.cs:69–377` and `AnthStat/NutriDataCalc.cs:85–158`. Units in the scoring layer are kg, cm, skinfold mm and BMI in kg/m².

**Saved programs.** The guide uses `ASSIGN BMIZ = ZSCORE("CDC 2000", "BMI", BMI, AgeMonths, Gender)` and `ASSIGN BMIP = PFROMZ(BMIZ)`. Sex is 1 for male, 2 for female. For weight by size, the Nutrition form passes **cm, kg** for CDC and **kg, cm** for WHO. Preserve this at the language boundary. Test WHO's standing-height branch separately: the Enter wrapper checks argument four against 0–60 even though the form passes cm. In this revision both Classic Analysis rules immediately throw “no longer supported”. Enter dispatches both, and its PFROMZ rounds the normal percentile to two decimals and caps the upper result at 99.99. Recommend restoring the guide's Analysis functions and documenting the difference. [Guide pp. 11-14–11-16](https://www.cdc.gov/epiinfo/user-guide/nutritional-anthropometry/nutritionfunctions.html). See both `Epi.Core.Interpreter/Rules/Functions/Rule_{ZSCORE,PFROMZ}.cs:28`, `Epi.Core.EnterInterpreter/Rules/EpiFunctions.cs:245–250`, and Enter's `Rule_PFROMZ.cs:41–59`.

**The sample is executable evidence.** In `Epi.Core/Projects/Nutrition/Nutrition.mdb`, `metaViews.CheckCode` for PatientVisits uses MONTHS(birth, visit), converts inches and pounds, selects WHO below 24 months and CDC from 24 months, and computes the percentile from the formatted z-score. It records Edema but the Calculations subroutine does not use it or apply a 0.7 cm correction. Its H/L flags generally begin at z ≥ 2 or ≤ −2. The BMI “OK” condition compares raw BMI to −2 and can overwrite L. Preserve the form's own check code. Test the 3 children and 11 linked visits, including incomplete visits. One 73-month visit stores BMI 15.8448812, BMIZ 0.33 and BMIP 62.93. These values test form behavior, including rounding.

## How to score a new measurement

Keep the original units, position and age. Epi Info looks up sex-specific month rows and interpolates LMS between adjacent rows, or half-centimetre rows for WHO weight by size. Its numeric flag uses distance from the median in half-intervals to ±2 SD. Use that path to check historic form results. For new WHO assessments use exact days between birth and measurement for under-fives. Convert supplied fractional months using 30.4375 days per month. Before day 731 add 0.7 cm to standing height, except before nine months. For that younger group anthro 1.1.0 clears the standing position and uses the recorded centimetres. From day 731 subtract 0.7 cm from recumbent length. Keep the converted measurement beside the original. With oedema, suppress weight-for-age, weight-for-size and BMI scores. Height and circumference can still be assessed. See `AnthStat/NutriDataCalc.cs:5178–5215,5832–6068` and [WHO's scoring rules](https://worldhealthorganization.github.io/anthro/reference/anthro_zscores.html).

For measurement x, L is the transformation power, M the median and S the coefficient of variation. Compute z = ((x/M)^L − 1)/(L·S), or ln(x/M)/S when L = 0. Percentile = 100·Φ(z). For WHO's restricted tails, let X(k) be the measurement at z = k. Above +3 use 3 + (x − X(3))/(X(3) − X(2)). Below −3 use −3 + (x − X(−3))/(X(−2) − X(−3)). The interval on the same side of the median supplies the SD23 step. Use each indicator's specified method. Keep ordinary CDC 2000 LMS separate from extended BMI charts. [WHO scoring source](https://github.com/WorldHealthOrganization/anthro/blob/master/R/z-score-helper.R), [CDC equations](https://www.cdc.gov/growthcharts/cdc-data-files.htm), `AnthStat/NutriDataCalc.cs:5914–5940,6137–6163`.

Keep plausibility flags separate from the visit form's H/L labels. WHO flags weight-for-age outside [−6,+5], length/height-for-age outside [−6,+6], and weight-for-size, BMI, head, arm and skinfolds outside [−5,+5] where available. Preserve a flagged score for review. Missing or out-of-domain inputs yield missing with a reason. CDC's current SAS flags use **modified** z and indicator-specific limits (weight −5/+8, height −5/+4, BMI −4/+8). [WHO indicator routines](https://github.com/WorldHealthOrganization/anthro/tree/master/R), [CDC SAS definitions](https://www.cdc.gov/growth-chart-training/hcp/computer-programs/sas.html).

## Which tables ship with the program (decided)

All three references ship inside the download, as their publishers
released them. Apache-2.0 covers our code only; each table keeps its own
terms, the way the fonts keep theirs.

- **CDC 2000 — public domain.** CDC says public-domain material "may be
  freely used or reproduced without obtaining copyright permission".
  Ship the original NCHS files unchanged, pinned by checksum, credit
  CDC/NCHS, link to the originals, and keep the non-endorsement notice.
  [CDC files](https://www.cdc.gov/growthcharts/cdc-data-files.htm),
  [reuse terms](https://www.cdc.gov/other/agencymaterials.html).
- **WHO 2006 (0–5) and WHO 2007 (5–19) — shipped under WHO's terms.**
  Epi Info Sieben is free, non-commercial public-health software, which
  is the use WHO's terms allow: inclusion "in other products for public
  health purposes", with attribution, no modification and no commercial
  promotion. So we:
  - ship WHO's expanded tables **byte for byte as published** (the program
    reads them; it never edits or re-publishes changed copies), pinned by
    checksum;
  - credit WHO and link to the official pages and terms;
  - state in `WHO-NOTICE.txt`, the README and the About/Help text that the
    tables are © WHO, used for non-commercial public-health purposes under
    WHO's terms, that WHO does not endorse this program, and that they are
    **not** covered by Apache-2.0 — anyone redistributing the program
    commercially must check WHO's terms or remove the tables.
  [2006 tables](https://www.who.int/tools/child-growth-standards/standards),
  [2007 tables](https://www.who.int/tools/growth-reference-data-for-5to19-years),
  [WHO data terms](https://www.who.int/about/policies/publishing/data-policy/terms-and-conditions),
  [WHO copyright](https://www.who.int/about/policies/publishing/copyright).
- WHO's R packages (`anthro`, `anthroplus`; GPL-3) are used only as test
  oracles outside the program, not shipped.

## Other decisions

- **ZSCORE and PFROMZ in Analysis:** restore them as the guide documents
  them (CDC's last code disabled them in Classic Analysis; Enter kept them).
  Note the difference in the README.
- **NCHS 1977/78:** uses the five percentile tables in the bundled Epi Info 7 NutriDataCalc.cs (Apache-2.0, see NOTICE). The build checks the source checksum. Forty C# fixture results cover both sexes, each indicator, endpoints and interpolation.

## Build and test in small commits

Each numbered step is one commit. After each, run the workspace test gate with CDC samples, two build jobs and the 6 GB cap. Repeat with PostgreSQL on the final candidate. Keep oracle versions, input units, expected outputs and table hashes with the fixtures.

1. **First useful result.** Add a pure anthropometry module to epi-stats. Load the bundled WHO 0–5 tables (unmodified, checksum verified) and return weight-for-age, length/height-for-age and weight-for-length/height with percentile, flag and missing reason. Check both sexes, medians, both tails, day 730/731, oedema, missing sex, and first/last table rows against R's `anthro_zscores`.
2. **Complete WHO 0–5.** Add BMI, head and arm circumference, subscapular and triceps skinfolds. Check the 91-day lower boundary for arm and skinfolds, missing position and both length/height domains. Compare rounded z to the oracle within 0.005 SD, unrounded values to an independent LMS calculation within 1e−8 SD, percentiles within 0.005 percentage points, flags and missingness exactly. Apply the oracle's rounding before testing its flags. [WHO R functions](https://github.com/WorldHealthOrganization/anthro).
3. **Add CDC 2000.** Check every series against CDC's SAS output or published LMS values. The 9-month boy weighing 9.7 kg gives z 0.207 and the 58th percentile at CDC's printed precision. Exercise infant/child overlap, half-month bins and modified-z cutoffs. [CDC worked example](https://www.cdc.gov/growthcharts/cdc-data-files.htm).
4. **Add WHO 2007.** Check fractional months, both sexes and oedema against `anthroplus_zscores`. Pin the oracle: v1.1.0 accepts ages from 60 to under 229 months, with weight-for-age ending before 121. Test these endpoints separately from Enter's limits. [WHO example](https://github.com/WorldHealthOrganization/anthroplus), [release history](https://github.com/WorldHealthOrganization/anthroplus/releases).
5. **Run saved expressions.** Implement the two function names in epi-analysis's existing evaluator (`src/program/interp/functions.rs`). Enter's check code and calculated fields already call it. Compare a grid of historical calls directly with the C# library, then run the Nutrition project on a copy. Check units, reference switch, rounded fields, parent links, failed saves and recovery. Report a missing or corrupted table before changing derived fields.
6. **Expose one visit in StatCalc**, accessible from the start window. Select reference, sex, age or dates, units, position and oedema. Show score, percentile, flag and reference together. Check the display against the same fixtures. A following commit can add a Dashboard growth chart for one child's visits, checked against guide pp. 11-6–11-13.

Decisions taken by the owner (2026-12-02): ship all three references with their own notices; restore ZSCORE and PFROMZ in Analysis. NCHS 1977/78 was first left out, then added in v0.1.8 (see below).

WHO 2007 assessments start at 61 months, the first row of the published
tables. The anthroplus 1.1.0 oracle also scores month 60. For younger
children use WHO 2006. Its expanded tables reach day 1856, while anthro
1.1.0 returns missing from 60 months. The final month is checked against
the published WHO 2006 values.

After v0.1.7 the owner approved the Dashboard growth chart and a separate NCHS 1977/78 implementation once its tables and results are verified. See the [next-version plan](next-version.md).
