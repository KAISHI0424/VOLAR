//! `volar stall --at-cl` (T3749): the angle of attack at which the strips on
//! their section polars carry a given lift, between the angles of the table.

use serde_json::{Value, json};

use crate::modes_json::number;

/// The state that carries the lift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarriedAt {
    /// Its angle of attack, radians.
    pub alpha: f64,
    /// The deflection (degrees) of the control that holds the moment.
    pub trim: Option<f64>,
    /// The airplane's profile drag coefficient there.
    pub cdvis: f64,
    /// The induced drag coefficient, with `--induced-drag`.
    pub cdind: Option<f64>,
    /// The pitching moment coefficient.
    pub cm: f64,
    /// How many strips are past their section's largest lift, or its least
    /// upside down.
    pub stalled: usize,
}

/// A lift coefficient asked for and the state that carries it, or why none
/// does.
#[derive(Debug, Clone, PartialEq)]
pub struct AtLift {
    /// The lift coefficient.
    pub cl: f64,
    /// The speed whose level flight needs it, with `--at-speed` (T3788).
    pub speed: Option<f64>,
    /// The state, or a message.
    pub found: Result<CarriedAt, String>,
}

/// Two solved angles (radians) with their lift coefficients.
pub type Bracket = [(f64, f64); 2];

/// The two neighbouring solved ones of `states` (an angle in radians and its
/// lift, in any order) with the lift `cl` between them: the first pair on the
/// way from the angle nearest to zero, up where that one lifts less and down
/// where it lifts more. So of the angles with this lift it is the one before
/// the stall.
///
/// # Errors
/// A message where nothing solved, or the lift on that way stays below `cl`
/// (above it on the way down).
pub fn between(states: &[(f64, Option<f64>)], cl: f64) -> Result<Bracket, String> {
    let mut solved: Vec<(f64, f64)> = (states.iter())
        .filter_map(|(alpha, cl)| Some((*alpha, (*cl)?)))
        .collect();
    solved.sort_by(|a, b| a.0.total_cmp(&b.0));
    let first = (0..solved.len()).min_by(|a, b| {
        let from_zero = |k: &usize| solved[*k].0.abs();
        from_zero(a).total_cmp(&from_zero(b))
    });
    let first = first.ok_or("no angle has a solution")?;
    let up = solved[first].1 <= cl;
    let way: Vec<(f64, f64)> = if up {
        solved[first..].to_vec()
    } else {
        solved[..=first].iter().rev().copied().collect()
    };
    let there = |lift: f64| if up { lift >= cl } else { lift <= cl };
    if let Some(k) = way.iter().position(|s| there(s.1)) {
        return Ok([way[k.saturating_sub(1)], way[k]]);
    }
    let further = |a: (f64, f64), b: (f64, f64)| match up {
        true if b.1 > a.1 => b,
        false if b.1 < a.1 => b,
        _ => a,
    };
    let last = way[way.len() - 1];
    let most = way.into_iter().reduce(further).expect("the first is in it");
    let which = if up { "largest" } else { "least" };
    let past = match (most.0 == last.0, up) {
        (false, _) => "",
        (true, true) => "; a larger angle may carry it",
        (true, false) => "; a smaller angle may carry it",
    };
    Err(format!(
        "no angle given carries it, the {which} CL is {:.4} at alpha {:.4} deg{past}",
        most.1,
        most.0.to_degrees()
    ))
}

/// How near the lift of the state found is to the one asked for.
pub const TOLERANCE: f64 = 1e-9;

/// The angle between those of `bracket` where `lift` is `cl` to
/// [`TOLERANCE`], and what it gives beside the lift there; by false position
/// with a bisection every third step.
///
/// # Errors
/// A message where an angle has no solution, or the lift jumps past `cl`.
pub fn search<T>(
    bracket: Bracket,
    cl: f64,
    lift: impl Fn(f64) -> Option<(f64, T)>,
) -> Result<(f64, T), String> {
    let at = |alpha: f64| {
        lift(alpha).ok_or_else(|| format!("no solution at alpha {:.4} deg", alpha.to_degrees()))
    };
    for (alpha, of) in bracket {
        if of == cl {
            return Ok((alpha, at(alpha)?.1));
        }
    }
    let [mut a, mut b] = bracket.map(|(alpha, of)| (alpha, of - cl));
    // The lift at an end left alone twice counts half (Illinois).
    let mut side = 0;
    let mut lifts = [bracket[0].1, bracket[1].1];
    for step in 1..=80 {
        let x = match step % 3 {
            0 => 0.5 * (a.0 + b.0),
            _ => (a.0 * b.1 - b.0 * a.1) / (b.1 - a.1),
        };
        let (of, more) = at(x)?;
        let off = of - cl;
        if off.abs() <= TOLERANCE {
            return Ok((x, more));
        }
        if (off < 0.0) == (a.1 < 0.0) {
            (a, lifts[0]) = ((x, off), of);
            if side == 1 {
                b.1 *= 0.5;
            }
            side = 1;
        } else {
            (b, lifts[1]) = ((x, off), of);
            if side == 2 {
                a.1 *= 0.5;
            }
            side = 2;
        }
        // So near one another a continuous lift differs by far less.
        if (b.0 - a.0).abs() < 1e-7 && (lifts[1] - lifts[0]).abs() > 1e-4 {
            break;
        }
    }
    let between = [a.0, b.0].map(f64::to_degrees);
    Err(format!(
        "the lift jumps past it at alpha {:.4} deg",
        0.5 * (between[0] + between[1])
    ))
}

impl AtLift {
    /// The line for stderr; `control` holds the moment.
    #[must_use]
    pub fn line(&self, control: Option<&str>) -> String {
        let speed = self.speed.map(|v| format!("at speed {v}: "));
        let cl = format!("{}CL {:.4}", speed.unwrap_or_default(), self.cl);
        let at = match &self.found {
            Err(why) => return format!("{cl}: {why}"),
            Ok(at) => at,
        };
        let held = control
            .zip(at.trim)
            .map(|(name, deg)| format!(", held by {name} {deg:.4} deg"));
        let induced = at.cdind.map(|cd| format!(", CDind {cd:.5}"));
        let stalled = match at.stalled {
            0 => "no strip stalled".to_string(),
            1 => "1 strip stalled".to_string(),
            n => format!("{n} strips stalled"),
        };
        // A moment held at zero is zero to rounding, on either side.
        let cm = format!("{:.5}", at.cm);
        let cm = if cm == "-0.00000" { &cm[1..] } else { &cm };
        format!(
            "{cl} at alpha {:.4} deg{}: CDvis {:.5}{}, Cm {cm}, {stalled}",
            at.alpha.to_degrees(),
            held.unwrap_or_default(),
            at.cdvis,
            induced.unwrap_or_default(),
        )
    }

    /// Its JSON, angles in degrees: only `CL`, a null `alpha` and the
    /// `message` where no state carries the lift; and the `speed`.
    #[must_use]
    pub fn json(&self) -> Value {
        let mut v = self.state_json();
        if let Some(speed) = self.speed {
            v["speed"] = number(speed);
        }
        v
    }

    /// [`Self::json`] without the speed.
    fn state_json(&self) -> Value {
        let at = match &self.found {
            Err(why) => return json!({"CL": number(self.cl), "alpha": null, "message": why}),
            Ok(at) => at,
        };
        let mut v = json!({
            "CL": number(self.cl),
            "alpha": number(at.alpha.to_degrees()),
            "CDvis": number(at.cdvis),
            "Cm": number(at.cm),
            "stalled": at.stalled,
            "message": null,
        });
        if let Some(cd) = at.cdind {
            v["CDind"] = number(cd);
        }
        if let Some(trim) = at.trim {
            v["trim"] = number(trim);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lift curve that peaks at 12 degrees and at -10 upside down.
    fn curve(deg: f64) -> f64 {
        match deg {
            d if d > 12.0 => 1.2 - 0.05 * (d - 12.0),
            d if d < -10.0 => -1.0 - 0.02 * (d + 10.0),
            d => 0.1 * d,
        }
    }

    fn states(degs: &[f64]) -> Vec<(f64, Option<f64>)> {
        let of = |d: &f64| (d.to_radians(), Some(curve(*d)));
        degs.iter().map(of).collect()
    }

    fn found(degs: &[f64], cl: f64) -> Result<f64, String> {
        let lift = |alpha: f64| Some((curve(alpha.to_degrees()), ()));
        let (alpha, ()) = search(between(&states(degs), cl)?, cl, lift)?;
        Ok(alpha.to_degrees())
    }

    #[test]
    fn a_moment_held_at_zero_has_no_sign() {
        for (cm, want) in [
            (-4e-12, "0.00000"),
            (0.0, "0.00000"),
            (-0.0, "0.00000"),
            (-6e-6, "-0.00001"),
            (-0.25, "-0.25000"),
        ] {
            let at = CarriedAt {
                alpha: 0.0,
                trim: Some(-1.5),
                cdvis: 0.01,
                cdind: None,
                cm,
                stalled: 0,
            };
            let line = AtLift {
                cl: 0.5,
                speed: None,
                found: Ok(at),
            }
            .line(Some("elevator"));
            let words =
                "CL 0.5000 at alpha 0.0000 deg, held by elevator -1.5000 deg: CDvis 0.01000";
            assert_eq!(line, format!("{words}, Cm {want}, no strip stalled"));
        }
    }

    #[test]
    fn the_angle_is_the_one_before_the_stall() {
        let wide = [-20.0, -10.0, -3.0, 2.0, 7.0, 12.0, 20.0];
        let backwards: Vec<f64> = wide.iter().rev().copied().collect();
        for (cl, want) in [
            (0.95, 9.5),
            (0.2, 2.0),
            (0.0, 0.0),
            (-0.85, -8.5),
            (1.2, 12.0),
        ] {
            for degs in [&wide[..], &backwards] {
                let got = found(degs, cl).unwrap();
                assert!((got - want).abs() < 2e-8, "{cl}: {got}");
            }
        }
        // Angles past the stall alone, down through the lift.
        let past = found(&[14.0, 18.0, 22.0], 1.0).unwrap_err();
        assert_eq!(
            past,
            "no angle given carries it, the least CL is 1.1000 at alpha 14.0000 deg; a smaller angle may carry it"
        );
    }

    #[test]
    fn a_lift_out_of_reach_is_told() {
        let all = [-20.0, -10.0, 0.0, 12.0, 20.0];
        for (degs, cl, want) in [
            (&all[..], 1.3, "largest CL is 1.2000 at alpha 12.0000 deg"),
            (&all, -1.1, "least CL is -1.0000 at alpha -10.0000 deg"),
            (
                &all[2..4],
                1.3,
                "largest CL is 1.2000 at alpha 12.0000 deg; a larger angle may carry it",
            ),
        ] {
            let got = found(degs, cl).unwrap_err();
            assert_eq!(got, format!("no angle given carries it, the {want}"));
        }
        assert_eq!(
            between(&[(0.0, None)], 1.0).unwrap_err(),
            "no angle has a solution"
        );
        assert!(between(&[], 1.0).is_err());
    }

    #[test]
    fn a_jump_and_an_angle_without_a_solution_are_told() {
        let bracket = [(0.0, 0.0), (0.2, 1.0)];
        let jump = |a: f64| Some((if a < 0.1 { 0.3 } else { 0.9 }, ()));
        let got = search(bracket, 0.5, jump).unwrap_err();
        assert_eq!(got, "the lift jumps past it at alpha 5.7296 deg");
        let none = |a: f64| (a < 0.08).then_some((5.0 * a, ()));
        let got = search(bracket, 0.5, none).unwrap_err();
        assert_eq!(got, "no solution at alpha 5.7296 deg");
    }
}
