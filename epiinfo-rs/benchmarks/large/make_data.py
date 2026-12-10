"""Synthetic benchmark data: 287,783 rows x 47 columns (numbers, text,
dates, Yes/No, missing values), the size of the reported Analysis lag.
Fixed seed, so every run makes the same file.  python3 make_data.py out.csv"""
import csv, random, sys, datetime

ROWS, SEED = 287_783, 20261210
rng = random.Random(SEED)
villages = [f"Village {i:03d}" for i in range(400)]
diagnoses = ["Malaria", "Diarrhoea", "ARI", "Dengue", "TB", "Injury", "Other"]
start = datetime.date(2020, 1, 1)

def maybe(v, p=0.05):
	return "" if rng.random() < p else v

head = (["ID", "Age", "Sex", "Village", "Diagnosis", "VisitDate", "Ill", "Weight", "Height", "Temp"]
	+ [f"N{i:02d}" for i in range(1, 21)] + [f"T{i:02d}" for i in range(1, 11)]
	+ [f"D{i}" for i in range(1, 4)] + [f"Y{i}" for i in range(1, 5)])
assert len(head) == 47
with open(sys.argv[1], "w", newline="") as f:
	w = csv.writer(f)
	w.writerow(head)
	for i in range(1, ROWS + 1):
		row = [i, maybe(rng.randint(0, 90)), maybe(rng.choice("MF")), maybe(rng.choice(villages)),
			maybe(rng.choice(diagnoses)), maybe((start + datetime.timedelta(rng.randint(0, 2000))).isoformat()),
			maybe(rng.choice(["Yes", "No"])), maybe(round(rng.uniform(3, 90), 1)),
			maybe(round(rng.uniform(50, 190), 1)), maybe(round(rng.gauss(37.2, 0.8), 1))]
		row += [maybe(round(rng.gauss(50, 15), 2)) for _ in range(20)]
		row += [maybe(rng.choice(["alpha", "beta", "gamma", "delta", "epsilon"]) + str(rng.randint(0, 99))) for _ in range(10)]
		row += [maybe((start + datetime.timedelta(rng.randint(0, 2000))).isoformat()) for _ in range(3)]
		row += [maybe(rng.choice(["Yes", "No"])) for _ in range(4)]
		w.writerow(row)
