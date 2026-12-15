# R reference for Spearman's rho and percentile bootstrap intervals.
# Rscript oracle/spearman_bootstrap.R > crates/epi-stats/tests/fixtures/spearman_bootstrap_r.csv
# Observed rho: stats::cor(method = "spearman").
# R's RNG is not shared with Rust. Instead, every fixed resample's indices and
# rho are printed below; the tests reproduce those rhos and the default type-7
# quantile() percentile interval without relying on either program's RNG.

num <- function(x) if (is.character(x)) x else sprintf("%.17g", x)
emit <- function(kind, name, index = "", indices = "", rho = "", lower = "", upper = "") {
  cat(paste(kind, name, index, indices, num(rho), num(lower), num(upper), sep = "|"), "\n")
}
cat("kind|name|index|indices|rho|lower|upper\n")

samples <- list(
  tied = list(x = c(1, 2, 2, 4, 5, 8, 8, 10), y = c(2, 1, 4, 3, 7, 6, 9, 8)),
  negative = list(x = c(1, 2, 3, 4, 5, 6, 7), y = c(9, 8, 6, 7, 4, 2, 1)),
  small = list(x = c(1, 3, 2, 6, 4), y = c(2, 5, 1, 4, 8))
)
set.seed(7301)
resamples <- 50
for (name in names(samples)) {
  x <- samples[[name]]$x
  y <- samples[[name]]$y
  values <- paste(paste(x, collapse = " "), paste(y, collapse = " "), sep = ";")
  emit("data", name, indices = values, rho = cor(x, y, method = "spearman"))
  n <- length(x)
  indices <- matrix(integer(), nrow = resamples, ncol = n)
  rho <- numeric(resamples)
  for (b in seq_len(resamples)) {
    indices[b, ] <- sample.int(n, n, replace = TRUE)
    rho[b] <- cor(x[indices[b, ]], y[indices[b, ]], method = "spearman")
    emit("resample", name, b, paste(indices[b, ], collapse = " "), rho[b])
  }
  interval <- quantile(rho, probs = c(.025, .975), names = FALSE, type = 7)
  emit("ci", name, lower = interval[1], upper = interval[2])
}
