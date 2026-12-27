# Rscript --vanilla oracle/checks.R > crates/epi-stats/tests/fixtures/checks_r.csv
# Each case includes the input vectors followed by the numerical references.
suppressPackageStartupMessages({
    library(car)
    library(lmtest)
    library(sandwich)
    library(emmeans)
})
emit <- function(kind, id, ...) {
    values <- as.numeric(c(...))
    stopifnot(all(is.finite(values)))
    cat(paste(c(kind, id, sprintf("%.17g", values)), collapse = ","), "\n", sep = "")
}
groups <- function(id, g, level = .95) {
    for (v in g) emit("group", id, v)
    d <- stack(setNames(g, seq_along(g)))
    a <- leveneTest(values ~ ind, data = d, center = median)
    emit("levene", id, a[1,2], a$Df, a[1,3])
    n <- lengths(g)
    m <- sapply(g, mean)
    v <- sapply(g, var)
    if (length(g) == 2) {
        pooled <- sqrt(sum((n-1)*v) / sum(n-1))
        emit("d", id, (m[1]-m[2])/pooled)
    }
    if (all(v > 0)) {
        a <- oneway.test(values ~ ind, data = d, var.equal = FALSE)
        emit("welch", id, a$statistic, a$parameter, a$p.value)
    }
    k <- length(g)
    for (ij in combn(k, 2, simplify = FALSE)) {
        u <- v[ij]/n[ij]
        df <- sum(u)^2 / sum(u^2/(n[ij]-1))
        delta <- diff(m[ij])
        scale <- sqrt(sum(u)/2)
        half <- qtukey(level, k, df)*scale
        emit("games", id, level, ij-1, delta, delta-half, delta+half,
             ptukey(abs(delta)/scale, k, df, lower.tail = FALSE))
    }
}
groups("two", list(c(2,3,5,9,9), c(1,2,6,7,11,12,13)), .9)
groups("balanced", list(c(2,3,3,8,11), c(5,7,8,9,10), c(4,8,11,14,15)))
groups("four", list(c(1,2,6,7), c(2,2,3,8,12), c(3,4,4,6,7,8), c(6,8,9,11,12,15,17)))
groups("constant", list(rep(4,5), c(2,3,5,9,11,13)))

ranks <- list(small = c(1,-2,3,4,-5,6), ties = c(-2,2,3,3,-4,5,6),
              zeros = c(0,1,2,-3,4,0), noise = c(.1+.2,-.3,-.4,.5,.8),
              boundary = 1:50 * rep(c(-1,1),25), exact = 1:49)
for (id in names(ranks)) {
    d <- ranks[[id]]
    z <- signif(d, 14)
    used <- sum(z != 0)
    exact <- used < 50 && !anyDuplicated(abs(z)) && all(z != 0)
    a <- wilcox.test(z, exact = exact, correct = TRUE)
    emit("signed", id, a$statistic, a$p.value, exact, used, length(z)-used, d)
}
for (n in c(4, 17, 71)) {
    a <- cor.test(seq_len(n), cos(seq_len(n)*1.3), method = "pearson", conf.level = .95)
    emit("pearson", n, a$estimate, n, .95, a$conf.int)
}

model <- function(id, shift, level) {
    i <- 1:24
    g <- factor(rep(1:3, c(6,8,10)))
    a <- (i*7) %% 19
    b <- (i^2 + 3*i) %% 17
    y <- 15 + a*.37 - b*.6 + c(0,2,-1)[g] + ((i*13) %% 11 - 5)*(1+i/40)
    a <- a + shift
    d <- data.frame(y, g, a, b)
    m <- lm(y ~ g + a + b, data = d)
    x <- model.matrix(m)[,-1]
    for (j in i) emit("record", id, y[j], x[j,])
    bp <- bptest(m, studentize = TRUE)
    emit("bp", id, level, bp$statistic, bp$parameter, bp$p.value)
    emit("cooks", id, cooks.distance(m))
    emit("leverage", id, hatvalues(m))
    emit("standardized", id, rstandard(m))
    hc <- vcovHC(m, type = "HC3")
    ct <- coeftest(m, vcov. = hc, df = df.residual(m))
    ci <- coefci(m, vcov. = hc, level = level, df = df.residual(m))
    for (j in c(2:5,1)) emit("hc3", id, ct[j,1:2], ci[j,], ct[j,3:4])
    v <- vif(m)
    for (j in 1:3) emit("gvif", id, j-1, v[j,1:2])
    e <- emmeans(m, "g", level = level)
    means <- as.data.frame(confint(e, level = level))
    for (j in 1:3) {
        emit("row", id, j==2, j==3, mean(a), mean(b))
        emit("mean", id, means$emmean[j], means$SE[j], means$lower.CL[j], means$upper.CL[j])
    }
    pw <- summary(pairs(e, reverse = TRUE), infer = c(TRUE, TRUE),
                  adjust = "tukey", level = level)
    # revpairwise orders by the second index.
    for (j in 1:3) emit("pair", id, combn(3,2)[,j]-1, pw$estimate[j],
                        pw$lower.CL[j], pw$upper.CL[j], pw$p.value[j])
}
model("ordinary", 0, .95)
model("shifted", 10000, .90)

smooth <- function(id, x, y) {
    a <- lowess(x, y, f = 2/3, iter = 3, delta = 0.01 * diff(range(x)))
    emit("x", id, x)
    emit("y", id, y)
    emit("sorted", id, a$x)
    emit("fit", id, a$y)
}
smooth("five", c(4,2,3,1,5), c(8,7,4,2,5))
smooth("flat", rep(7, 9), c(2,1,5,8,20,5,9,10,50))
smooth("ties", c(1,1,1,1,1,1,1,1,2,3,3,4), c(5,8,3,5,1,7,6,9,2,3,6,8))
set.seed(631)
for (n in c(8, 15, 36, 79, 101, 200)) {
    x <- runif(n)^2
    if (n == 36) x <- round(x, 1)
    y <- sin(8*x) + rnorm(n, sd = .21)
    y[3] <- 10
    smooth(paste0("random", n), x, y)
}
