# R reference for normal Q-Q plots and Shapiro-Wilk tests.
# Rscript oracle/normality_reference.R > crates/epi-stats/tests/fixtures/normality_r.csv
# Uses stats::shapiro.test, stats::qqnorm and the type-7 quartiles from stats::qqline.

samples <- list(
  n3 = c(1, 2, 4),
  n5 = c(1, 2, 3, 4, 10),
  n6_ties = c(1, 1, 2, 3, 5, 8),
  n11 = c(-1.7, -1, -1, -.73, -.61, -.5, -.24, .45, .62, .81, 1),
  n12 = c(4, 1, 7, 2, 8, 5, 3, 6, 9, 10, 12, 11),
  n20_skewed = c(1, 2, 2, 3, 3, 4, 5, 8, 8, 9, 10, 12, 15, 18, 20, 25, 30, 40, 60, 100)
)
num <- function(x) sprintf("%.17g", x)
cat("name|values|w|p|qq_x|qq_y|intercept|slope\n")
for (name in names(samples)) {
  x <- samples[[name]]
  s <- shapiro.test(x)
  q <- qqnorm(x, plot.it = FALSE)
  o <- order(q$x)
  probs <- c(.25, .75)
  yq <- quantile(x, probs, names = FALSE, type = 7)
  xq <- qnorm(probs)
  slope <- diff(yq) / diff(xq)
  intercept <- yq[1] - slope * xq[1]
  cat(paste(name, paste(num(x), collapse = " "), num(s$statistic), num(s$p.value),
            paste(num(q$x[o]), collapse = " "), paste(num(q$y[o]), collapse = " "),
            num(intercept), num(slope), sep = "|"), "\n", sep = "")
}
# R's upper limit: shapiro.test(sin(1:5000) + (1:5000) / 5000).
i <- 1:5000
x <- sin(i) + i / 5000
s <- shapiro.test(x)
cat(paste("n5000", "", num(s$statistic), num(s$p.value), "", "", "", "", sep = "|"), "\n")
