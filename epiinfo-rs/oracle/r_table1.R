# TABLE1 oracle: gtsummary::tbl_summary() numbers for the test data in
# crates/epi-analysis tests (TABLE1). Run from epiinfo-rs:
#   Rscript oracle/r_table1.R > oracle/table1_expected.tsv
# Columns: variable, row label, No, Yes, Overall (stat_0), p-value.
# gtsummary quartiles are quantile(type = 2).
suppressPackageStartupMessages(library(gtsummary))

d <- data.frame(
  Age = c(1:6, 3, 5, 7, 9, 11, NA, 100),
  Sex = c("F", "F", "F", "M", "M", NA, "F", "M", "M", "M", "M", "M", "F"),
  Visit = as.Date("2026-01-01") + c(0:5, 2, 4, 6, 8, 10, NA, 99),
  Ill = c(rep(c("No", "Yes"), each = 6), NA)
)
d <- d[!is.na(d$Ill), ]   # TABLE1 ... BY drops records with a missing BY value

one <- function(age_stat, pvalue) {
  t <- tbl_summary(
    d, by = Ill,
    type = list(Age ~ "continuous", Visit ~ "continuous"),
    statistic = list(Age ~ age_stat, Visit ~ "{median} [{p25}, {p75}]",
                     Sex ~ "{n} ({p}%)"),
    digits = list(Age ~ 2, Sex ~ c(0, 1)),
    missing = "ifany", missing_text = "Missing"
  ) |> add_overall(last = TRUE)
  if (pvalue) t <- add_p(t, test = list(Age ~ if (grepl("mean", age_stat)) "t.test" else "kruskal.test",
                                     Sex ~ "fisher.test", Visit ~ "kruskal.test"),
                         pvalue_fun = function(p) format(p, digits = 6))
  b <- t$table_body
  b$p.value <- if (pvalue) ifelse(b$row_type == "label", format(b$p.value, digits = 6), "") else ""
  N <- c("N", "N", sum(d$Ill == "No"), sum(d$Ill == "Yes"), nrow(d), "")
  rbind(N, as.matrix(b[, c("variable", "label", "stat_1", "stat_2", "stat_0", "p.value")]))
}
cat("# mean (SD), with p-values\n")
write.table(one("{mean} ({sd})", TRUE), sep = "\t", row.names = FALSE, col.names = FALSE, quote = FALSE)
cat("# median [Q1, Q3], with p-values\n")
write.table(one("{median} [{p25}, {p75}]", TRUE), sep = "\t", row.names = FALSE, col.names = FALSE, quote = FALSE)
