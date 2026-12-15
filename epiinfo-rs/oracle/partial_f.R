# R reference for partial F-tests of categorical predictors in linear models.
# Rscript oracle/partial_f.R > crates/epi-analysis/tests/fixtures/partial_f_r.csv
# Uses stats::anova(reduced, full) on the same complete records.

samples <- list(
  group_only = data.frame(
    y = c(1, 2, 4, 3, 3, 5, 4, 6, 7, 8, 9, 10),
    group = rep(c("a", "b", "c"), each = 4)
  ),
  adjusted = data.frame(
    y = c(2, 4, 3, 5, 7, 4, 6, 8, 7, 9, 8, 10, 9, 12, 14),
    x = 1:15,
    group = rep(c("a", "b", "c"), each = 5)
  ),
  two_factors = data.frame(
    y = c(1, 3, 2, 4, 3, 5, 4, 6, 7, 9, 8, 10),
    group = rep(c("a", "b", "c"), each = 4),
    other = rep(c("No", "Yes"), 6)
  ),
  no_intercept = data.frame(
    y = c(1, 2, 4, 3, 3, 5, 4, 6, 7, 8, 9, 10),
    group = rep(c("a", "b", "c"), each = 4)
  )
)
num <- function(x) sprintf("%.17g", x)
cat("name|y|x|group|other|term|reduced_df|reduced_rss|df|ss|f|p\n")
emit <- function(name, d, reduced, full, term) {
  a <- anova(lm(reduced, d), lm(full, d))
  value <- function(v) if (is.null(v)) "" else paste(v, collapse = " ")
  cat(paste(name, value(d$y), value(d$x), value(d$group), value(d$other), term,
            num(a[1, "Res.Df"]), num(a[1, "RSS"]), num(a[2, "Df"]),
            num(a[2, "Sum of Sq"]), num(a[2, "F"]), num(a[2, "Pr(>F)"]),
            sep = "|"), "\n")
}
emit("group_only", samples$group_only, y ~ 1, y ~ group, "G")
emit("adjusted", samples$adjusted, y ~ x, y ~ x + group, "G")
emit("two_factors", samples$two_factors, y ~ other, y ~ group + other, "G")
emit("two_factors", samples$two_factors, y ~ group, y ~ group + other, "H")
emit("no_intercept", samples$no_intercept, y ~ 1, y ~ group - 1, "G")
