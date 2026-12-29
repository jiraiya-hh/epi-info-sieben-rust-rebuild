# From the workspace root: Rscript --vanilla oracle/logistic_checks.R
# Made-up records only. Keep full precision for the Rust comparisons.
set.seed(74183)
path <- "crates/epi-stats/tests/fixtures/logistic_checks.txt"
out <- file(path, "w")
emit <- function(key, ...) {
    cat(key, sprintf("%.17g", c(...)), sep = "|", file = out)
    cat("\n", file = out)
}

# Base R from the published Hosmer-Lemeshow definition, without ResourceSelection.
calibration <- function(y, p) {
    cuts <- unique(quantile(p, probs = seq(0, 1, 1/10)))
    g <- length(cuts) - 1
    group <- cut(p, cuts, include.lowest = TRUE)
    o <- rowsum(cbind(y, 1-y), group)
    e <- rowsum(cbind(p, 1-p), group)
    stat <- sum((o-e)^2/e)
    if (g > 2) emit("hl", stat, g-2, pchisq(stat, g-2, lower.tail = FALSE)) else emit("hl", NA_real_)
    emit("bins", as.vector(t(cbind(e[,1], o[,1]-e[,1])/rowSums(o))))
}

for (id in c("normal", "curve", "split")) {
    n <- 120
    x <- runif(n, -2, 2)
    z <- factor(sample(1:3, n, replace = TRUE))
    eta <- -0.3 + 0.6*x + c(0, -0.8, 0.7)[z]
    if (id == "curve") eta <- eta + 1.4*x^2 - 1.2
    y <- if (id == "split") as.numeric(x > 0) else rbinom(n, 1, plogis(eta))
    model <- glm(y ~ x + z, family = binomial)
    p <- fitted(model)
    cat(id, "\n", sep = "", file = out)
    emit("x", x)
    emit("z", as.numeric(z))
    emit("y", y)
    eps <- 10*.Machine$double.eps
    emit("counts", sum(y), model$rank-1, min(sum(y), n-sum(y))/(model$rank-1))
    emit("flags", max(p[y == 0]) < min(p[y == 1]), any(p < eps | p > 1-eps), model$converged)
    emit("fitted", p)
    emit("leverage", hatvalues(model))
    emit("cook", cooks.distance(model))
    emit("curvature", car::residualPlots(model, plot = FALSE, tests = FALSE)["x",])
    emit("vif", as.vector(t(car::vif(model))))
    calibration(y, p)
    emit("auc", pROC::auc(y, p, quiet = TRUE))
}
close(out)
