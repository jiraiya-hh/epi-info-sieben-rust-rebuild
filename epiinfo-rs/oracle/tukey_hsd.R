# R reference for Tukey HSD after one-way ANOVA and the studentized range.
# Rscript oracle/tukey_hsd.R > crates/epi-stats/tests/fixtures/tukey_hsd_r.csv
# Uses stats::TukeyHSD(stats::aov()), stats::ptukey and stats::qtukey.

samples <- list(
  balanced = list(a = c(1, 2, 4, 3), b = c(3, 5, 4, 6), c = c(7, 8, 9, 10)),
  unbalanced = list(a = c(1, 2, 4), b = c(3, 5, 4, 6, 8), c = c(7, 8, 9, 10)),
  four_groups = list(a = c(2, 4, 3), b = c(4, 6, 5, 7), c = c(8, 9, 7), d = c(1, 3, 2, 4)),
  two_groups = list(a = c(1, 2, 4, 3), b = c(3, 5, 4, 6))
)
num <- function(x) sprintf("%.17g", x)
cat("kind|name|values|first|second|diff|lower|upper|p\n")
for (name in names(samples)) {
  g <- samples[[name]]
  y <- unlist(g, use.names = FALSE)
  group <- factor(rep(names(g), lengths(g)), levels = names(g))
  h <- TukeyHSD(aov(y ~ group))$group
  values <- paste(sapply(g, paste, collapse = " "), collapse = ";")
  for (i in seq_len(nrow(h))) {
    pair <- strsplit(rownames(h)[i], "-", fixed = TRUE)[[1]]
    cat(paste("hsd", name, values, pair[1], pair[2], num(h[i, "diff"]),
              num(h[i, "lwr"]), num(h[i, "upr"]), num(h[i, "p adj"]), sep = "|"), "\n")
  }
}
for (df in c(2, 5, 9, 12, 100, 30000)) {
  for (k in c(2, 3, 5)) {
    q <- qtukey(.95, k, df)
    p <- ptukey(3.25, k, df, lower.tail = FALSE)
    cat(paste("range", paste0("k", k, "_df", df), "", "", "", "", q, "", p, sep = "|"), "\n")
  }
}
