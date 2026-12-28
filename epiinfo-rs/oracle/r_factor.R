# From the workspace root: Rscript oracle/r_factor.R
library(survival)
set.seed(4261)
n <- 80
code <- sample(rep(1:4, each = n / 4))
x <- sample(-10:10, n, replace = TRUE)
flag <- sample(c(FALSE, TRUE), n, replace = TRUE)
y <- round(8 + code + x / 5 + flag + rnorm(n, sd = 4), 3)
event <- rbinom(n, 1, plogis(-1 + code / 3 + x / 10 + flag / 2))
days <- sample(1:30, n, replace = TRUE)
folder <- "crates/epi-analysis/tests/fixtures"
input <- data.frame(code, x, flag = ifelse(flag, "Yes", "No"), y, event, days)
write.csv(input, file.path(folder, "factor_data.csv"), row.names = FALSE, quote = FALSE)

group <- factor(code, levels = 1:4, labels = c("West", "East", "South", "North"))
results <- function(g) {
  linear <- lm(y ~ g + x + flag)
  binary <- glm(event ~ g + x + flag, family = binomial, control = glm.control(epsilon = 1e-14))
  hazard <- coxph(Surv(days, event) ~ g + x + flag, ties = "breslow")
  rows <- function(model, fit, cols) {
    s <- coef(summary(fit))
    if (model != "cox") s <- s[c(2:nrow(s), 1), ]
    data.frame(model, reference = levels(g)[1], term = rownames(s),
               coef = s[, cols[1]], se = s[, cols[2]], p = s[, cols[3]])
  }
  rbind(rows("lm", linear, c(1, 2, 4)), rows("glm", binary, c(1, 2, 4)),
        rows("cox", hazard, c(1, 3, 5)))
}
out <- rbind(results(group), results(relevel(group, ref = "South")))
write.csv(out, file.path(folder, "factor_r.csv"), row.names = FALSE, quote = FALSE)
