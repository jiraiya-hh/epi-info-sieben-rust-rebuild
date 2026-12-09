//! Native equivalents of the two legacy objects in chapter 13.
use super::Expr;
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub struct Objects(BTreeMap<String, String>);

impl Objects {
    pub fn define(&mut self, alias: &str, class: &str) -> Result<(), String> {
        let name = class.rsplit(['/', '\\']).next().unwrap_or(class).to_ascii_lowercase();
        if !matches!(name.as_str(), "eiepiwk.epiweek" | "getglobaluniqueid.wsc") {
            return Err(format!("No portable implementation for {class}."));
        }
        self.0.insert(alias.to_ascii_uppercase(), name);
        Ok(())
    }

    pub fn bind(&self, expr: &mut Expr) -> Result<(), String> {
        match expr {
            Expr::Call(name, args) => {
                if let Some((alias, method)) = name.split_once('!') {
                    let class =
                        self.0.get(alias).ok_or_else(|| format!("Unknown object {alias}."))?;
                    *name = match (class.as_str(), method) {
                        ("eiepiwk.epiweek", "EPIWEEK" | "GETEPIWEEK") => "EPIWEEK",
                        ("eiepiwk.epiweek", "EPIYEARWEEK" | "GETEPIYEARWEEK") => "EPIYEARWEEK",
                        ("getglobaluniqueid.wsc", "GETGLOBALUNIQUEID" | "GETGUID") => "NEWGUID",
                        _ => return Err(format!("Unknown method {alias}!{method}.")),
                    }
                    .into();
                }
                for arg in args {
                    self.bind(arg)?;
                }
            }
            Expr::Bin(_, left, right) => {
                self.bind(left)?;
                self.bind(right)?;
            }
            Expr::Not(arg) | Expr::Neg(arg) => self.bind(arg)?,
            _ => {}
        }
        Ok(())
    }
}
