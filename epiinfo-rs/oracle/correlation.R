# Rscript oracle/correlation.R > crates/epi-stats/tests/fixtures/correlation.csv
for (n in c(3:12, 30, 60, 200, 1290, 1291)) {
  x <- seq_len(n)
  perm <- rank((x * 37) %% (n + 7), ties.method = "first")
  for (y in list(perm, -perm, ceiling(perm / 2), x, -x)) {
    a <- cor.test(x, y)
    b <- suppressWarnings(cor.test(x, y, method = "spearman"))
    ci <- if (n < 4) c(NaN, NaN) else a$conf.int
    values <- c(a$estimate, a$p.value, ci, b$estimate, b$p.value)
    cat(paste(y, collapse = " "), paste(sprintf("%.17g", values), collapse = ","), sep = "|")
    cat("\n")
  }
}
