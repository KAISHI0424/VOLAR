//! `--state-from FILE` of `volar derivs` (T1656) and `volar survey` (T2855):
//! the state that `volar trim --json` or `volar solve --json` holds for a run
//! case, read back as the options `--alpha`, `--beta`, `--roll-rate`,
//! `--pitch-rate`, `--yaw-rate` and `--control` would set it.

use std::path::Path;

use serde_json::Value;
use volar_cli::cli::CaseArg;

/// The state options one case of a `volar trim --json` output stands for.
#[derive(Debug, Default, PartialEq)]
pub struct TrimmedState {
    /// Alpha, degrees.
    pub alpha: f64,
    /// Beta, degrees.
    pub beta: f64,
    /// p'b/2V, qc/2V and r'b/2V (stability axes); a zero rate is left out,
    /// as `volar_lsp::run::trimmed_state` leaves it out, so a case without a
    /// `.run` file (whose rates are zero) runs.
    pub rates: [Option<f64>; 3],
    /// Each control's deflection, degrees, in the file's order.
    pub controls: Vec<(String, f64)>,
}

/// The state of run case `case` (which must be one case) in the `volar trim
/// --json` output at `path`, or the message that says why there is none.
pub fn read(path: &Path, case: &CaseArg) -> Result<TrimmedState, String> {
    let CaseArg::One(n) = *case else {
        return Err(
            "--state-from reads one run case: give --case N (not a list or all)".to_string(),
        );
    };
    let shown = path.display();
    let bytes = crate::input::read(path).map_err(|e| format!("can't read {shown}: {e}"))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("can't read {shown}: stream did not contain valid UTF-8"))?;
    let json: Value =
        serde_json::from_str(&text).map_err(|e| format!("{shown} is not JSON: {e}"))?;
    let Some(cases) = json["cases"].as_array() else {
        return Err(format!(
            "{shown} holds no list of cases (write it with `volar trim --json`)"
        ));
    };
    let Some(c) = cases.iter().find(|c| c["case"].as_u64() == Some(n as u64)) else {
        let have: Vec<String> = cases
            .iter()
            .filter_map(|c| c["case"].as_u64().map(|k| k.to_string()))
            .collect();
        return Err(format!(
            "{shown} has no run case {n} (it holds {})",
            if have.is_empty() {
                "none".to_string()
            } else {
                have.join(", ")
            }
        ));
    };
    let number = |key: &str| {
        c["state"][key]
            .as_f64()
            .ok_or_else(|| format!("{shown}: run case {n} has no number state.{key}"))
    };
    let alpha = number("alpha")?;
    let beta = number("beta")?;
    let mut rates = [None; 3];
    for (k, key) in ["p'b/2V", "qc/2V", "r'b/2V"].into_iter().enumerate() {
        let x = number(key)?;
        rates[k] = (x != 0.0).then_some(x);
    }
    let mut controls = Vec::new();
    for k in c["controls"].as_array().into_iter().flatten() {
        match (k["name"].as_str(), k["deflection"].as_f64()) {
            (Some(name), Some(d)) => controls.push((name.to_string(), d)),
            _ => {
                return Err(format!(
                    "{shown}: run case {n} has a control without a name and a number deflection"
                ));
            }
        }
    }
    Ok(TrimmedState {
        alpha,
        beta,
        rates,
        controls,
    })
}
