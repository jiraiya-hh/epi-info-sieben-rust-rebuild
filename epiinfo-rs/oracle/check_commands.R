# R reference for CHECKS=ON of REGRESS and MEANS, on made-up records.
# Rscript oracle/check_commands.R  (writes both files below)
suppressPackageStartupMessages({ library(car); library(emmeans) })
out <- "crates/epi-analysis/tests/fixtures/"
set.seed(41)
n <- 60
d <- data.frame(Clinic = rep(c("A", "B", "C"), c(24, 20, 16)),
                Fever = rep(c("No", "Yes"), length.out = n),
                Age = round(runif(n, 5, 70)), Weight = round(rnorm(n, 60, 9), 1))
d$Days <- round(4 + 0.05 * d$Age + 0.04 * d$Weight + 2 * (d$Clinic == "B") +
  0.06 * d$Age * (d$Clinic == "C") + (d$Fever == "Yes") + rnorm(n), 1)
write.csv(d, paste0(out, "check_commands.csv"), row.names = FALSE, quote = FALSE)
d$Clinic <- factor(d$Clinic); d$Fever <- factor(d$Fever)
m <- lm(Days ~ Clinic + Fever + Age + Weight, d)
num <- function(x) sprintf("%.17g", x)
lines <- c()
add <- function(name, ...) lines <<- c(lines, paste(c(name, num(c(...))), collapse = "|"))
for (g in c("Clinic", "Fever")) for (v in c("Age", "Weight")) {
  a <- anova(m, update(m, paste(". ~ . +", g, ":", v)))
  add(paste0("slope ", g, " ", v), a$F[2], a$Df[2], a$Res.Df[2], a$`Pr(>F)`[2])
}
ss <- Anova(m, type = 2)
sse <- ss["Residuals", "Sum Sq"]
v <- vif(m)
for (t in rownames(v)) add(paste("term", t), ss[t, "F value"], ss[t, "Pr(>F)"],
                           ss[t, "Sum Sq"] / (ss[t, "Sum Sq"] + sse), v[t, 3])
for (g in c("Clinic", "Fever")) {
  e <- summary(emmeans(m, g)); p <- summary(pairs(emmeans(m, g), reverse = TRUE), infer = TRUE)
  for (i in seq_len(nrow(e))) add(paste("mean", g, e[i, 1]), e$emmean[i], e$lower.CL[i], e$upper.CL[i], e$SE[i])
  for (i in seq_len(nrow(p))) add(paste("pair", g, p$contrast[i]), p$estimate[i], p$lower.CL[i], p$upper.CL[i], p$p.value[i])
}
cooks <- sort(cooks.distance(m), decreasing = TRUE)[1:3]
for (i in 1:3) add(paste("cook", names(cooks)[i]), cooks[i])
for (i in seq_len(n)) add("plot", fitted(m)[i], resid(m)[i], rstandard(m)[i], hatvalues(m)[i],
                              cooks.distance(m)[i])
writeLines(lines, paste0(out, "check_commands_r.txt"))
