# R reference for paired effect size, one-way ANOVA eta-squared and Cramer's V.
# Rscript oracle/effect_sizes.R > crates/epi-stats/tests/fixtures/effect_sizes_r.csv
# Paired CI and test: stats::t.test(..., paired = TRUE).
# Cohen's dz = mean(d) / sd(d), where d = first - second.
# Eta-squared = SS_between / (SS_between + SS_within), from stats::aov().
# Cramer's V = sqrt(chi_square / (n * min(rows - 1, columns - 1))),
# with the uncorrected Pearson chi-square from stats::chisq.test().

num <- function(x) if (is.character(x)) x else sprintf("%.17g", x)
emit <- function(kind, name, values, n = "", mean = "", sd = "", lower = "",
                 upper = "", t = "", df = "", p = "", effect = "") {
  cat(paste(kind, name, values, n, num(mean), num(sd), num(lower), num(upper),
            num(t), num(df), num(p), num(effect), sep = "|"), "\n")
}
cat("kind|name|values|n|mean|std_dev|lower|upper|t|df|p|effect\n")

paired <- list(
  increase = list(first = c(8, 10, 12, 9, 11, 14), second = c(7, 11, 10, 10, 9, 13)),
  negative = list(first = c(3, 5, 8, 13, 21), second = c(5, 4, 10, 15, 25)),
  tied = list(first = c(1, 1, 2, 3, 5, 8), second = c(0, 2, 2, 1, 4, 7))
)
for (name in names(paired)) {
  x <- paired[[name]]$first
  y <- paired[[name]]$second
  values <- paste(paste(x, collapse = " "), paste(y, collapse = " "), sep = ";")
  test <- t.test(x, y, paired = TRUE)
  d <- x - y
  dz <- mean(d) / sd(d)
  emit("paired", name, values, length(d), mean(d), sd(d), test$conf.int[1],
       test$conf.int[2], unname(test$statistic), unname(test$parameter),
       test$p.value, dz)
}

samples <- list(
  balanced = list(a = c(1, 2, 4, 3), b = c(3, 5, 4, 6), c = c(7, 8, 9, 10)),
  unbalanced = list(a = c(1, 2, 4), b = c(3, 5, 4, 6, 8), c = c(7, 8, 9, 10)),
  four_groups = list(a = c(2, 4, 3), b = c(4, 6, 5, 7), c = c(8, 9, 7), d = c(1, 3, 2, 4)),
  two_groups = list(a = c(1, 2, 4, 3), b = c(3, 5, 4, 6))
)
for (name in names(samples)) {
  g <- samples[[name]]
  y <- unlist(g, use.names = FALSE)
  group <- factor(rep(names(g), lengths(g)), levels = names(g))
  ss <- summary(aov(y ~ group))[[1]][["Sum Sq"]]
  eta_squared <- ss[1] / sum(ss)
  values <- paste(sapply(g, paste, collapse = " "), collapse = ";")
  emit("anova", name, values, length(y), effect = eta_squared)
}

tables <- list(
  two_by_two = matrix(c(2, 1, 1, 3), nrow = 2, byrow = TRUE),
  three_by_two = matrix(c(1, 2, 1, 1, 2, 0), nrow = 3, byrow = TRUE),
  three_by_three = matrix(c(8, 2, 1, 3, 7, 2, 1, 4, 9), nrow = 3, byrow = TRUE)
)
for (name in names(tables)) {
  table <- tables[[name]]
  chi <- unname(chisq.test(table, correct = FALSE)$statistic)
  v <- sqrt(chi / (sum(table) * min(nrow(table) - 1, ncol(table) - 1)))
  values <- paste(apply(table, 1, paste, collapse = " "), collapse = ";")
  emit("cramer", name, values, sum(table), effect = v)
}
