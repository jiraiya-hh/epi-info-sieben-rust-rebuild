# R reference for REGRESS ... RESIDUALS, corresponding to plot(lm) panels 1–2.
# Rscript oracle/regression_diagnostics.R > crates/epi-analysis/tests/fixtures/regression_diagnostics_r.csv
x <- 1:4
y <- c(2, 1, 5, 4)
m <- lm(y ~ x)
fitted <- fitted(m)
residual <- resid(m)
standardized <- residual / sigma(m)
q <- qqnorm(standardized, plot.it = FALSE)
o <- order(q$x)
probs <- c(.25, .75)
yq <- quantile(standardized, probs, names = FALSE, type = 7) # qqline
xq <- qnorm(probs)
slope <- diff(yq) / diff(xq)
intercept <- yq[1] - slope * xq[1]
num <- function(x) sprintf("%.17g", x)
cat("fitted|residual|qq_x|qq_y|intercept|slope\n")
for (i in seq_along(fitted)) {
  cat(paste(num(fitted[i]), num(residual[i]), num(q$x[o][i]), num(q$y[o][i]),
            num(intercept), num(slope), sep = "|"), "\n", sep = "")
}
