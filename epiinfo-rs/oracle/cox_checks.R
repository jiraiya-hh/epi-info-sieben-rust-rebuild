# From the workspace root: Rscript --vanilla oracle/cox_checks.R
# Made-up records only. Reference package: survival 3.8-6.
library(survival)
set.seed(8029)
out <- file("crates/epi-stats/tests/fixtures/cox_checks.txt", "w")
emit <- function(key, ...) {
    cat(key, sprintf("%.17g", c(...)), sep = "|", file = out)
    cat("\n", file = out)
}
for (id in c("proportional", "crossing", "ties", "strata", "factor")) {
    n <- 100
    x <- runif(n, -2, 2)
    arm <- sample(0:1, n, replace = TRUE)
    site <- rep(0:1, n/2)
    group <- factor(sample(1:3, n, replace = TRUE))
    rate <- exp(0.4*x + 0.25*arm)
    failure <- rexp(n, rate)
    if (id == "crossing") {
        early <- ifelse(arm == 1, 3, 0.3)
        late <- ifelse(arm == 1, 0.3, 3)
        failure <- pmin(failure/early, 0.4) + pmax(0, failure - 0.4*early)/late
    }
    censor <- rexp(n, 0.25)
    t <- pmin(failure, censor)
    event <- as.numeric(failure <= censor)
    if (id == "ties") t <- ceiling(6*t)
    form <- switch(id,
        strata = Surv(t, event) ~ x + arm + strata(site),
        factor = Surv(t, event) ~ x + group,
        Surv(t, event) ~ x + arm)
    fit <- coxph(form, ties = "breslow")
    z <- cox.zph(fit)
    cat(id, "\n", sep = "", file = out)
    emit("time", t)
    emit("event", event)
    emit("x", x)
    emit("other", if (id == "factor") as.numeric(group) else arm)
    emit("site", site)
    emit("counts", sum(event), length(coef(fit)), sum(event)/length(coef(fit)))
    emit("ph", as.vector(t(z$table)))
    full <- update(fit, . ~ . + I(x^2))
    lr <- 2*(full$loglik[2] - fit$loglik[2])
    emit("square", lr, pchisq(lr, 1, lower.tail = FALSE))
    # car warns about the missing intercept. A stratum has no coefficient.
    v <- car::vif(fit)
    if (is.matrix(v)) v <- v[names(fit$assign), , drop = FALSE]
    if (!is.matrix(v)) v <- cbind(v, 1, sqrt(v))
    emit("vif", as.vector(t(v)))
    d <- residuals(fit, type = "dfbetas")
    at <- arrayInd(order(abs(d), decreasing = TRUE)[1:3], dim(d))
    emit("pull", as.vector(t(cbind(at, d[at]))))
    emit("km", z$x)
    for (j in seq_len(ncol(z$y))) {
        emit(paste0("y", j), z$y[,j])
        line <- plot(z, var = j, plot = FALSE)
        emit(paste0("smooth", j), as.vector(rbind(line$x, line$y[,1])))
    }
}
close(out)
