//! Whole-number helpers: `isprime(97)`, `factors(360)`, `divisors(36)`, `nextprime(100)`,
//! `totient(36)`, `fib(30)`, `digsum(12345)`.

use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};

use crate::error::EvalError;
use crate::solution::{Answer, Item, Solution, Step, Verification};

use super::algebra::steps_solution;

/// Largest number that trial division handles quickly.
const LIMIT: u64 = 1_000_000_000_000_000;
const FIB_LIMIT: u64 = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    IsPrime,
    Factors,
    Divisors,
    NextPrime,
    Totient,
    Fib,
    DigitSum,
}

pub struct Request {
    kind: Kind,
    n: BigInt,
}

/// Every name this module answers to, with the kind it means.
pub const NAMES: &[(&str, Kind)] = &[
    ("is_prime", Kind::IsPrime),
    ("prime_factors", Kind::Factors),
    ("divisors", Kind::Divisors),
    ("next_prime", Kind::NextPrime),
    ("euler_totient", Kind::Totient),
    ("fibonacci", Kind::Fib),
    ("digit_sum", Kind::DigitSum),
    // Older names, still accepted.
    ("isprime", Kind::IsPrime),
    ("factors", Kind::Factors),
    ("factor", Kind::Factors),
    ("primefactors", Kind::Factors),
    ("nextprime", Kind::NextPrime),
    ("totient", Kind::Totient),
    ("phi_n", Kind::Totient),
    ("fib", Kind::Fib),
    ("digsum", Kind::DigitSum),
];

pub fn request(input: &str) -> Option<Request> {
    let lower = input.trim().to_ascii_lowercase();
    let open = lower.find('(')?;
    let inner = lower[open + 1..].strip_suffix(')')?;
    let name = lower[..open].trim();
    let kind = NAMES.iter().find(|(n, _)| *n == name)?.1;
    let text = inner.trim().replace('_', "");
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(Request {
        kind,
        n: text.parse().ok()?,
    })
}

fn too_big(n: &BigInt) -> EvalError {
    EvalError::Domain(format!(
        "{n} is too large for this helper; the limit is {LIMIT} (10^15)"
    ))
}

/// Trial division: the prime factors with their exponents.
fn factorise(mut n: u64) -> Vec<(u64, u32)> {
    let mut out = Vec::new();
    let mut p = 2;
    while p * p <= n {
        if n.is_multiple_of(p) {
            let mut e = 0;
            while n.is_multiple_of(p) {
                n /= p;
                e += 1;
            }
            out.push((p, e));
        }
        p += if p == 2 { 1 } else { 2 };
    }
    if n > 1 {
        out.push((n, 1));
    }
    out
}

fn mul_mod(a: u64, b: u64, m: u64) -> u64 {
    (u128::from(a) * u128::from(b) % u128::from(m)) as u64
}

fn pow_mod(mut base: u64, mut exp: u64, m: u64) -> u64 {
    let mut result = 1;
    base %= m;
    while exp > 0 {
        if exp & 1 == 1 {
            result = mul_mod(result, base, m);
        }
        base = mul_mod(base, base, m);
        exp >>= 1;
    }
    result
}

/// Miller-Rabin with the bases that are exact for every 64-bit number: a second method that
/// shares nothing with trial division.
fn miller_rabin(n: u64) -> bool {
    if n < 2 {
        return false;
    }
    for p in [2u64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        if n.is_multiple_of(p) {
            return n == p;
        }
    }
    let (mut d, mut r) = (n - 1, 0);
    while d % 2 == 0 {
        d /= 2;
        r += 1;
    }
    'bases: for a in [2u64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        let mut x = pow_mod(a, d, n);
        if x == 1 || x == n - 1 {
            continue;
        }
        for _ in 0..r - 1 {
            x = mul_mod(x, x, n);
            if x == n - 1 {
                continue 'bases;
            }
        }
        return false;
    }
    true
}

fn is_prime_by_division(n: u64) -> bool {
    n >= 2 && factorise(n).len() == 1 && factorise(n)[0].1 == 1
}

fn power_text(p: u64, e: u32) -> String {
    if e == 1 {
        p.to_string()
    } else {
        format!("{p}^{e}")
    }
}

fn product_text(factors: &[(u64, u32)]) -> String {
    factors
        .iter()
        .map(|(p, e)| power_text(*p, *e))
        .collect::<Vec<_>>()
        .join(" × ")
}

pub fn run(request: &Request) -> Result<Solution, EvalError> {
    let n = &request.n;
    if request.kind == Kind::Fib {
        return fib(n);
    }
    if request.kind == Kind::DigitSum {
        return digit_sum(n);
    }
    let value = n
        .to_u64()
        .filter(|v| *v <= LIMIT)
        .ok_or_else(|| too_big(n))?;
    match request.kind {
        Kind::IsPrime => is_prime(value),
        Kind::Factors => factors(value),
        Kind::Divisors => divisors(value),
        Kind::NextPrime => next_prime(value),
        Kind::Totient => totient(value),
        Kind::Fib | Kind::DigitSum => unreachable!("handled above"),
    }
}

fn is_prime(n: u64) -> Result<Solution, EvalError> {
    let factors = factorise(n);
    let prime = n >= 2 && factors.len() == 1 && factors[0].1 == 1;
    let (working, note, answer) = if n < 2 {
        (
            format!("{n} is below 2"),
            "Primes start at 2".to_string(),
            format!("{n} is not prime"),
        )
    } else if prime {
        (
            format!("no whole number from 2 to {} divides {n}", sqrt_floor(n)),
            "Try every divisor up to the square root".to_string(),
            format!("{n} is prime"),
        )
    } else {
        let d = factors[0].0;
        (
            format!("{n} ÷ {d} = {}", n / d),
            "Find the smallest divisor".to_string(),
            format!("{n} is not prime: {n} = {}", product_text(&factors)),
        )
    };
    let verification = if miller_rabin(n) == prime {
        Verification::Verified(
            "the Miller-Rabin test, a different method, gives the same answer".into(),
        )
    } else {
        Verification::Failed("trial division and Miller-Rabin disagree".into())
    };
    Ok(steps_solution(
        &format!("Is {n} prime?"),
        Item::Text(n.to_string()),
        vec![Step::note(Item::Text(working), note)],
        Answer::Items(vec![Item::Text(answer)]),
        verification,
        false,
    ))
}

fn sqrt_floor(n: u64) -> u64 {
    let mut r = (n as f64).sqrt() as u64;
    while r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

fn factors(n: u64) -> Result<Solution, EvalError> {
    if n < 2 {
        return Err(EvalError::Domain(
            "prime factors need a whole number of 2 or more".into(),
        ));
    }
    let list = factorise(n);
    let mut steps = Vec::new();
    let mut rest = n;
    let mut rows = Vec::new();
    for (p, e) in &list {
        for _ in 0..*e {
            rows.push(format!("{rest} ÷ {p} = {}", rest / p));
            rest /= p;
        }
    }
    steps.push(Step::note(
        Item::Text(rows.join("\n")),
        "Divide by the smallest prime that fits, again and again",
    ));
    let rebuilt: u128 = list.iter().map(|(p, e)| u128::from(*p).pow(*e)).product();
    let all_prime = list.iter().all(|(p, _)| miller_rabin(*p));
    let verification = if rebuilt == u128::from(n) && all_prime {
        Verification::Verified(format!(
            "multiplying the factors gives {n}, and each factor is prime"
        ))
    } else {
        Verification::Failed("the factors do not rebuild the number".into())
    };
    let text = if list.len() == 1 && list[0].1 == 1 {
        format!("{n} is prime")
    } else {
        format!("{n} = {}", product_text(&list))
    };
    Ok(steps_solution(
        &format!("Prime factors of {n}"),
        Item::Text(n.to_string()),
        steps,
        Answer::Items(vec![Item::Text(text)]),
        verification,
        false,
    ))
}

fn divisors(n: u64) -> Result<Solution, EvalError> {
    if n == 0 || n > 1_000_000_000_000 {
        return Err(EvalError::Domain(
            "divisors need a whole number from 1 to 10^12".into(),
        ));
    }
    let list = factorise(n);
    let mut all = vec![1u64];
    for (p, e) in &list {
        let current = all.clone();
        let mut power = 1u64;
        for _ in 0..*e {
            power *= p;
            all.extend(current.iter().map(|d| d * power));
        }
    }
    all.sort_unstable();
    let count_formula: u64 = list.iter().map(|(_, e)| u64::from(*e) + 1).product();
    let verification = if all.iter().all(|d| n.is_multiple_of(*d))
        && all.len() as u64 == count_formula
        && all.windows(2).all(|w| w[0] < w[1])
    {
        Verification::Verified(format!(
            "each one divides {n}, and the count matches the product of (exponent + 1) = {count_formula}"
        ))
    } else {
        Verification::Failed("the divisor list is wrong".into())
    };
    let sum: u128 = all.iter().map(|d| u128::from(*d)).sum();
    let shown = if all.len() > 200 {
        format!(
            "{} ... {}",
            all.iter()
                .take(100)
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            all.last().copied().unwrap_or(n)
        )
    } else {
        all.iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut solution = steps_solution(
        &format!("Divisors of {n}"),
        Item::Text(n.to_string()),
        vec![Step::note(
            Item::Text(if n == 1 {
                "1".to_string()
            } else {
                product_text(&list)
            }),
            "Factor into primes, then combine every choice of exponents",
        )],
        Answer::Items(vec![Item::Text(shown)]),
        verification,
        false,
    );
    solution
        .notices
        .push(format!("{} divisors; they add up to {sum}", all.len()));
    Ok(solution)
}

fn next_prime(n: u64) -> Result<Solution, EvalError> {
    let mut candidate = n + 1;
    while !miller_rabin(candidate) {
        candidate += 1;
    }
    let verification = if is_prime_by_division(candidate)
        && (n + 1..candidate).all(|k| !is_prime_by_division(k))
    {
        Verification::Verified(format!(
            "{candidate} is prime by trial division, and none of the numbers between {n} and it is"
        ))
    } else {
        Verification::Failed("trial division disagrees".into())
    };
    Ok(steps_solution(
        &format!("Next prime after {n}"),
        Item::Text(n.to_string()),
        vec![Step::note(
            Item::Text(format!("test {} up to {candidate}", n + 1)),
            "Check each number after it until one is prime",
        )],
        Answer::Items(vec![Item::Text(candidate.to_string())]),
        verification,
        false,
    ))
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn totient(n: u64) -> Result<Solution, EvalError> {
    if n == 0 {
        return Err(EvalError::Domain(
            "totient needs a whole number of 1 or more".into(),
        ));
    }
    let list = factorise(n);
    let mut value = n;
    for (p, _) in &list {
        value = value / p * (p - 1);
    }
    let verification = if n <= 200_000 {
        let counted = (1..=n).filter(|k| gcd(*k, n) == 1).count() as u64;
        if counted == value {
            Verification::Verified(format!(
                "counting the numbers up to {n} that share no factor with it also gives {value}"
            ))
        } else {
            Verification::Failed("the count differs".into())
        }
    } else {
        Verification::Unverified(
            "the number is too large to count every coprime number; the formula was applied once"
                .into(),
        )
    };
    let formula = if list.is_empty() {
        "1".to_string()
    } else {
        format!(
            "{n} × {}",
            list.iter()
                .map(|(p, _)| format!("(1 − 1/{p})"))
                .collect::<Vec<_>>()
                .join(" × ")
        )
    };
    Ok(steps_solution(
        &format!("Euler's totient of {n}"),
        Item::Text(n.to_string()),
        vec![Step::note(
            Item::Text(format!("{formula} = {value}")),
            "Multiply n by (1 − 1/p) for each prime p that divides it",
        )],
        Answer::Items(vec![Item::Text(format!(
            "{value} numbers from 1 to {n} share no factor with {n}"
        ))]),
        verification,
        false,
    ))
}

fn fib(n: &BigInt) -> Result<Solution, EvalError> {
    let k = n
        .to_u64()
        .filter(|k| *k <= FIB_LIMIT)
        .ok_or_else(|| EvalError::Domain(format!("fib is limited to 0 to {FIB_LIMIT}")))?;
    let (mut a, mut b) = (BigInt::zero(), BigInt::from(1));
    for _ in 0..k {
        let next = &a + &b;
        a = std::mem::replace(&mut b, next);
    }
    // Fast doubling: F(2m) = F(m)(2F(m+1) - F(m)), F(2m+1) = F(m)^2 + F(m+1)^2.
    fn doubling(k: u64) -> (BigInt, BigInt) {
        if k == 0 {
            return (BigInt::zero(), BigInt::from(1));
        }
        let (f, g) = doubling(k / 2);
        let c = &f * (&g * 2 - &f);
        let d = &f * &f + &g * &g;
        if k.is_multiple_of(2) {
            (c, d)
        } else {
            (d.clone(), c + d)
        }
    }
    let check = doubling(k).0;
    let verification = if check == a {
        Verification::Verified("the fast-doubling formula gives the same number".into())
    } else {
        Verification::Failed("the two methods disagree".into())
    };
    let mut solution = steps_solution(
        &format!("Fibonacci number {k}"),
        Item::Text(format!("F({k})")),
        vec![Step::note(
            Item::Text("0, 1, 1, 2, 3, 5, 8, 13, ... each is the sum of the two before".into()),
            "Add the previous two numbers, starting from 0 and 1",
        )],
        Answer::Items(vec![Item::Text(format!("F({k}) = {a}"))]),
        verification,
        false,
    );
    if a.to_string().len() > 12 {
        solution
            .notices
            .push(format!("{} digits", a.to_string().len()));
    }
    Ok(solution)
}

fn digit_sum(n: &BigInt) -> Result<Solution, EvalError> {
    let text = n.to_string();
    let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(10)).collect();
    let sum: u32 = digits.iter().sum();
    let working = format!(
        "{} = {sum}",
        digits
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(" + ")
    );
    // A number and its digit sum leave the same remainder after dividing by 9.
    let remainder = n % 9;
    let verification = if BigInt::from(sum) % 9 == remainder {
        Verification::Verified("the number and its digit sum have the same remainder mod 9".into())
    } else {
        Verification::Failed("the remainders mod 9 differ".into())
    };
    Ok(steps_solution(
        &format!("Digit sum of {text}"),
        Item::Text(text.clone()),
        vec![Step::note(Item::Text(working), "Add the digits")],
        Answer::Items(vec![Item::Text(sum.to_string())]),
        verification,
        false,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(input: &str) -> String {
        let r = request(input).expect("recognised");
        let s = run(&r).expect("runs");
        assert!(
            matches!(s.verification, Verification::Verified(_)),
            "{input}: {:?}",
            s.verification
        );
        format!("{:?}", s.answer)
    }

    #[test]
    fn answers_whole_number_questions() {
        assert!(answer("isprime(97)").contains("97 is prime"));
        assert!(answer("isprime(91)").contains("7 × 13"));
        assert!(answer("factors(360)").contains("2^3 × 3^2 × 5"));
        assert!(answer("divisors(36)").contains("1, 2, 3, 4, 6, 9, 12, 18, 36"));
        assert!(answer("nextprime(100)").contains("101"));
        assert!(answer("totient(36)").contains("12 numbers"));
        assert!(answer("fib(30)").contains("832040"));
        assert!(answer("digsum(12345)").contains("15"));
    }

    #[test]
    fn miller_rabin_matches_trial_division() {
        for n in 0..2000 {
            assert_eq!(miller_rabin(n), is_prime_by_division(n), "{n}");
        }
        assert!(miller_rabin(999_999_999_999_989));
    }

    #[test]
    fn leaves_other_input_alone() {
        assert!(request("isprime(x)").is_none());
        assert!(request("sin(30)").is_none());
        assert!(request("factors(3.5)").is_none());
    }
}
