# Reference for the global empirical Bayes rates in Analysis MAP.
# Run with Rscript oracle/r_ebest.R.
cases <- c(0, 8, 12, 2, 40, 6, 22, 3)
population <- c(500, 1200, 900, 25, 1600, 1000, 700, 800)
estmm <- spdep::EBest(cases, population)$estmm
cat(sprintf("%.10g", estmm), sep = "\n")
