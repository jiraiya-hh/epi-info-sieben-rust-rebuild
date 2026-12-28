# Independent reference for REGRESS: lm(). Terms listed predictors first,
# then the intercept (Epi Info's order).
#   Rscript oracle/r_linear.R oracle/linear_inputs.csv > crates/epi-stats/tests/fixtures/linear_r.csv
args <- commandArgs(trailingOnly = TRUE)
f <- function(x) sprintf("%.17g", x)
for (line in readLines(args[1])) {
  m <- do.call(rbind, lapply(strsplit(strsplit(line, ";")[[1]], " "), as.numeric))
  d <- as.data.frame(m); names(d) <- c("y", paste0("x", seq_len(ncol(m) - 1)))
  fit <- lm(y ~ ., data = d)
  s <- coef(summary(fit)); ci <- confint(fit, level = 0.95)
  t <- cbind(s[, 1], ci, s[, 2], s[, 3]^2, s[, 4])
  t <- t[c(2:nrow(t), 1), , drop = FALSE]
  a <- anova(fit); fs <- summary(fit)$fstatistic
  cor_t <- function(r, n) { tt <- sqrt((n - 2) * r^2 / (1 - r^2)); c(r, tt, 2 * pt(-tt, n - 2)) }
  cors <- if (ncol(m) == 2) c(cor_t(cor(d$x1, d$y), nrow(d)), cor_t(cor(d$x1, d$y, method = "spearman"), nrow(d))) else rep(NaN, 6)
  if (ncol(m) == 2) cors[6] <- suppressWarnings(cor.test(d$x1, d$y, method = "spearman"))$p.value
  g <- c(summary(fit)$r.squared, sum(a$`Sum Sq`[-nrow(a)]), fs[1], pf(fs[1], fs[2], fs[3], lower.tail = FALSE),
         deviance(fit), sum((d$y - mean(d$y))^2), cors)
  cat(line, "|", paste(f(t(t)), collapse = ","), "|", paste(f(g), collapse = ","), "\n", sep = "")
}
