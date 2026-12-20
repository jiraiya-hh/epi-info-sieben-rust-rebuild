# Queen neighbours and Getis-Ord Gi* on a grid. Run with Rscript oracle/r_localg.R.
x <- c(40, 35, 3, 1, 38, 32, 4, 2, 6, 5, 2, 1, 1, 2, 1, 0)
nb <- spdep::cell2nb(4, 4, type = "queen")
# Rust enumerates x first and y second, matching these row:column IDs.
stopifnot(identical(attr(nb, "region.id"), paste(rep(1:4, 4), rep(1:4, each = 4), sep = ":")))
for (i in seq_along(nb)) cat(paste(nb[[i]], collapse = ","), "\n", sep = "")
z <- spdep::localG(x, spdep::nb2listw(spdep::include.self(nb), style = "B"))
cat(sprintf("%.10g", z), sep = "\n")
