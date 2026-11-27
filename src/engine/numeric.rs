//! Numerical methods with their iterations recorded: root finding and integration.

use crate::config::Notation;
use crate::render::format_float;

fn num(x: f64) -> String {
    format_float(x, 12, Notation::Standard)
}

/// One root found numerically, with the iterations that produced it.
#[derive(Debug, Clone)]
pub struct FoundRoot {
    pub root: f64,
    pub log: Vec<String>,
    pub iterations: usize,
}

const MAX_ITERATIONS: usize = 200;

/// Finds roots of `f` on `[lo, hi]`: scan for sign changes, then refine each
/// bracket with safeguarded Newton iterations (bisection when Newton leaves
/// the bracket). The derivative is estimated numerically.
pub fn find_roots(
    f: &dyn Fn(f64) -> Option<f64>,
    lo: f64,
    hi: f64,
    samples: usize,
) -> Vec<FoundRoot> {
    let step = (hi - lo) / samples as f64;
    let mut roots: Vec<FoundRoot> = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    let mut values: Vec<Option<f64>> = Vec::with_capacity(samples + 1);
    for i in 0..=samples {
        let x = lo + step * i as f64;
        let Some(fx) = f(x).filter(|v| v.is_finite()) else {
            prev = None;
            values.push(None);
            continue;
        };
        values.push(Some(fx));
        if fx == 0.0 {
            push_root(
                &mut roots,
                FoundRoot {
                    root: x,
                    log: vec![format!("f({}) = 0 exactly at a sample point", num(x))],
                    iterations: 0,
                },
            );
        } else if let Some((px, pf)) = prev
            && pf * fx < 0.0
        {
            // A pole (sign change with huge values) is not a root.
            if let Some(found) = refine(f, px, x) {
                push_root(&mut roots, found);
            }
        }
        prev = Some((x, fx));
    }
    find_touching_roots(f, lo, step, &values, &mut roots);
    roots.sort_by(|a, b| a.root.total_cmp(&b.root));
    roots
}

/// Roots where the function touches zero without crossing it (such as `sin(x) = 1`): a local
/// minimum of |f| that reaches zero.
fn find_touching_roots(
    f: &dyn Fn(f64) -> Option<f64>,
    lo: f64,
    step: f64,
    values: &[Option<f64>],
    roots: &mut Vec<FoundRoot>,
) {
    for i in 1..values.len().saturating_sub(1) {
        let (Some(a), Some(b), Some(c)) = (values[i - 1], values[i], values[i + 1]) else {
            continue;
        };
        let same_side = a * b > 0.0 && b * c > 0.0;
        if !same_side || b.abs() > a.abs() || b.abs() > c.abs() || b.abs() > 0.1 {
            continue;
        }
        let (mut left, mut right) = (lo + step * (i - 1) as f64, lo + step * (i + 1) as f64);
        for _ in 0..200 {
            let (m1, m2) = (left + (right - left) / 3.0, right - (right - left) / 3.0);
            match (f(m1), f(m2)) {
                (Some(v1), Some(v2)) if v1.abs() < v2.abs() => right = m2,
                (Some(_), Some(_)) => left = m1,
                _ => break,
            }
        }
        let x = (left + right) / 2.0;
        if let Some(v) = f(x)
            && v.abs() < 1e-12
        {
            push_root(
                roots,
                FoundRoot {
                    root: x,
                    log: vec![format!(
                        "f({}) = {} touches zero without changing sign",
                        num(x),
                        num(v)
                    )],
                    iterations: 0,
                },
            );
        }
    }
}

fn push_root(roots: &mut Vec<FoundRoot>, found: FoundRoot) {
    if roots
        .iter()
        .all(|r| (r.root - found.root).abs() > 1e-9 * (1.0 + found.root.abs()))
    {
        roots.push(found);
    }
}

fn refine(f: &dyn Fn(f64) -> Option<f64>, mut a: f64, mut b: f64) -> Option<FoundRoot> {
    let (mut fa, fb) = (f(a)?, f(b)?);
    let mut log = vec![format!(
        "Sign change: f({}) = {} and f({}) = {}",
        num(a),
        num(fa),
        num(b),
        num(fb)
    )];
    let mut x = (a + b) / 2.0;
    let mut iterations = 0;
    while iterations < MAX_ITERATIONS {
        iterations += 1;
        let fx = f(x)?;
        // Narrow the bracket.
        if fa * fx < 0.0 {
            b = x;
        } else {
            a = x;
            fa = fx;
        }
        let h = 1e-6 * x.abs().max(1.0);
        let d = (f(x + h)? - f(x - h)?) / (2.0 * h);
        let newton = x - fx / d;
        let (next, method) =
            if d != 0.0 && newton.is_finite() && newton > a.min(b) && newton < a.max(b) {
                (newton, "Newton")
            } else {
                ((a + b) / 2.0, "bisection")
            };
        log.push(format!(
            "n = {iterations:<3} x = {:<22} f(x) = {:<22} ({method})",
            num(x),
            num(fx)
        ));
        let exact = fx == 0.0;
        let converged = exact || (next - x).abs() <= 1e-13 * (1.0 + x.abs());
        if !exact {
            x = next;
        }
        if converged {
            let fx = f(x)?;
            log.push(format!("Converged: x = {}, f(x) = {}", num(x), num(fx)));
            return if fx.abs() < 1e-6 * (1.0 + x.abs()) {
                Some(FoundRoot {
                    root: x,
                    log,
                    iterations,
                })
            } else {
                None
            };
        }
    }
    None
}

/// Result of adaptive Simpson integration.
#[derive(Debug, Clone)]
pub struct Integration {
    pub value: f64,
    pub error_estimate: f64,
    pub log: Vec<String>,
}

/// Composite Simpson's rule, doubling the number of intervals until two
/// successive estimates agree.
pub fn integrate(f: &dyn Fn(f64) -> Option<f64>, a: f64, b: f64) -> Option<Integration> {
    let mut n = 8usize;
    let mut log = Vec::new();
    let simpson = |n: usize| -> Option<f64> {
        let h = (b - a) / n as f64;
        let mut sum = f(a)? + f(b)?;
        for i in 1..n {
            let x = a + h * i as f64;
            sum += f(x)? * if i % 2 == 1 { 4.0 } else { 2.0 };
        }
        let v = sum * h / 3.0;
        v.is_finite().then_some(v)
    };
    let mut previous = simpson(n)?;
    log.push(format!(
        "Simpson's rule, {n:>6} intervals: {}",
        num(previous)
    ));
    while n < 1 << 20 {
        n *= 2;
        let current = simpson(n)?;
        let err = (current - previous).abs() / 15.0;
        log.push(format!(
            "Simpson's rule, {n:>6} intervals: {}   estimated error {}",
            num(current),
            num(err)
        ));
        if err <= 1e-12 * (1.0 + current.abs()) {
            return Some(Integration {
                value: current,
                error_estimate: err,
                log,
            });
        }
        previous = current;
    }
    let err = (previous - simpson(n / 2)?).abs() / 15.0;
    Some(Integration {
        value: previous,
        error_estimate: err,
        log,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_fixed_point_of_cosine() {
        let roots = find_roots(&|x| Some(x.cos() - x), -10.0, 10.0, 2000);
        assert_eq!(roots.len(), 1);
        assert!((roots[0].root - 0.7390851332151607).abs() < 1e-10);
        assert!(roots[0].log.iter().any(|l| l.contains("Newton")));
        assert!(roots[0].log.last().unwrap().starts_with("Converged"));
    }

    #[test]
    fn finds_all_sign_changes() {
        let roots = find_roots(&|x| Some(x.sin()), -7.0, 7.0, 2000);
        let found: Vec<f64> = roots.iter().map(|r| r.root).collect();
        assert_eq!(found.len(), 5, "{found:?}");
        for r in found {
            assert!((r / std::f64::consts::PI).round() * std::f64::consts::PI - r < 1e-9);
        }
    }

    #[test]
    fn poles_are_not_roots() {
        assert!(find_roots(&|x| Some(1.0 / x), -1.0, 1.0, 1001).is_empty());
    }

    #[test]
    fn exact_zero_at_a_sample_is_reported() {
        let roots = find_roots(&|x| Some(x), -1.0, 1.0, 100);
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].root, 0.0);
    }

    #[test]
    fn simpson_integrates_smooth_functions() {
        let i = integrate(&|x| Some(x.sin()), 0.0, std::f64::consts::PI).unwrap();
        assert!((i.value - 2.0).abs() < 1e-10);
        assert!(i.error_estimate < 1e-9);
        assert!(!i.log.is_empty());
        let e = integrate(&|x| Some(x.exp()), 0.0, 1.0).unwrap();
        assert!((e.value - (std::f64::consts::E - 1.0)).abs() < 1e-10);
    }

    #[test]
    fn integration_fails_cleanly_on_undefined_points() {
        assert!(integrate(&|x| if x == 0.0 { None } else { Some(1.0 / x) }, 0.0, 1.0).is_none());
    }
}
