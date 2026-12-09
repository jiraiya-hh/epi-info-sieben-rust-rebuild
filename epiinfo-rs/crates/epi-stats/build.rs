use std::{env, fs, path::PathBuf};
fn main() {
    historical_tables();
    for series in ["who2006", "cdc2000", "who2007"] {
        bundle(series);
    }
}
fn bundle(series: &str) {
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("tables").join(series);
    println!("cargo:rerun-if-changed={}", root.display());
    let mut source = String::from("&[\n");
    for line in fs::read_to_string(root.join("SHA256SUMS")).unwrap().lines() {
        let (hash, name) = line.split_once("  ").unwrap();
        let path = root.join(name);
        use sha2::{Digest, Sha256};
        assert_eq!(
            format!("{:x}", Sha256::digest(fs::read(&path).unwrap())),
            hash,
            "damaged growth table {name}"
        );
        source.push_str(&format!("({name:?}, {hash:?}, include_bytes!({path:?})),\n"));
    }
    source.push(']');
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{series}.rs")), source)
        .unwrap();
}

// Saved expressions use the coefficient rows from the reference implementation.
fn historical_tables() {
    use sha2::{Digest, Sha256};
    let path = "../../../cdc-epi-info-7/AnthStat/NutriDataCalc.cs";
    println!("cargo:rerun-if-changed={path}");
    let source =
        fs::read_to_string(path).expect("missing Epi Info AnthStat source").replace("\r\n", "\n");
    assert_eq!(
        format!("{:x}", Sha256::digest(source.as_bytes())),
        "226334192fd7466a719de16f9381305a7a46fc2a9b6d50b8db70fb9718b99549",
        "changed AnthStat source"
    );
    let mut out = String::from(
        "fn historical_rows(name:&str)->Option<&'static [[f64;5]]>{Some(match name {\n",
    );
    for (prefix, metrics) in [
        ("CDC", &["BMI", "Head", "HtAge", "LgthAge", "WtAge", "WtHt", "WtLgth"][..]),
        ("WHO2006", &["BMI", "Head", "HtAge", "WtAge", "WtHt", "WtLgth", "SSF", "TSF"][..]),
        ("WHO2007", &["BMI", "HtAge", "WtAge"][..]),
    ] {
        for metric in metrics {
            let name = format!("{prefix}{metric}");
            write_table(&mut out, &source, &name, 5);
        }
    }
    out.push_str("_=>return None,})}");
    out.push_str("\nfn nchs_rows(name:&str)->Option<&'static [[f64;9]]>{Some(match name {\n");
    for metric in ["HtAge", "LgthAge", "WtAge", "WtHt", "WtLgth"] {
        write_table(&mut out, &source, &format!("WHO1978{metric}"), 9);
    }
    out.push_str("_=>return None,})}");
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("enter_tables.rs"), out).unwrap();
}

fn write_table(out: &mut String, source: &str, name: &str, width: usize) {
    let (_, body) = source.split_once(&format!("double[,] {name} = {{")).unwrap();
    let (rows, _) = body.split_once("};").unwrap();
    out.push_str(&format!("{name:?}=> &[\n"));
    for row in rows.split('{').skip(1) {
        let (fields, _) = row.split_once('}').unwrap();
        let parsed: Vec<f64> = fields.split(',').map(|f| f.trim().parse().unwrap()).collect();
        assert_eq!(parsed.len(), width);
        out.push_str(&format!("{parsed:?},\n"));
    }
    out.push_str("],\n");
}
