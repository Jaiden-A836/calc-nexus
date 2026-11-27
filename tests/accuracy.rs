//! Known answers across maths, physics and chemistry, plus robustness and a randomized
//! check of exact arithmetic against an independent evaluation.

use calc_nexus::config::Settings;
use calc_nexus::engine::{Context, solve};
use calc_nexus::mode::Mode;
use calc_nexus::session::{Reply, Session};
use calc_nexus::terminal::Capabilities;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::Zero;

fn session() -> Session {
    Session::new(Settings::default(), None, Capabilities::PLAIN)
}

fn run(s: &mut Session, input: &str) -> String {
    match s.handle(input) {
        Reply::Output(t) | Reply::Error(t) => t,
        other => panic!("{input}: {other:?}"),
    }
}

#[test]
fn known_answers() {
    let table = [
        // arithmetic
        ("7!/(5!*2!)", "Answer   21"),
        ("2^3^2", "Answer   512"),
        ("-2^2", "Answer   -4"),
        ("(-2)^2", "Answer   4"),
        ("1/3 + 1/3 + 1/3", "Answer   1"),
        ("0.1 + 0.2", "Answer   0.3"),
        ("17 mod 5", "Answer   2"),
        ("-7 mod 3", "Answer   2"),
        ("gcd(48, 18)", "Answer   6"),
        ("lcm(4, 6)", "Answer   12"),
        ("5 choose 2", "Answer   10"),
        ("sqrt(2)^2", "Answer   2"),
        ("sqrt 144", "Answer   12"),
        ("sin 30", "Answer   1/2"),
        ("log2(1024)", "Answer   10"),
        ("-log10(1e-7)", "Answer   7"),
        ("0xFF", "Answer   255"),
        ("15% of 850", "Answer   127.5"),
        // units
        ("5 ft to cm", "152.4 cm"),
        ("1 lb to kg", "0.45359237 kg"),
        ("1 gal to L", "3.785411784 L"),
        ("32 degF to degC", "0 degC"),
        ("1 atm to kPa", "101.325 kPa"),
        ("1 kWh to J", "3600000 J"),
        ("760 torr to atm", "1 atm"),
        ("5 km + 300 m", "5.3 km"),
        ("10 N / 5 kg", "2 m/s^2"),
        // algebra and calculus
        ("x^2 - 4x + 4 = 0", "x = 2"),
        ("3x + 5 = 20", "x = 5"),
        ("x + y = 10; x - y = 2", "x = 6"),
        ("factor(x^2 - 9)", "(x + 3)(x - 3)"),
        ("diff(x^3, x)", "3x^2"),
        ("diff(sin(x)*cos(x), x)", "cos(x)^2 - sin(x)^2"),
        ("integrate(x^2, x)", "x^3 / 3 + C"),
        ("integrate(sin(x), x, 0, pi)", "2"),
        ("limit(sin(x)/x, x, 0)", "1"),
        ("det([[1,2],[3,4]])", "-2"),
        ("rank([[1,2],[2,4]])", "1"),
        ("[[1,2],[3,4]]^-1", "3/2"),
        ("mean(2, 4, 6)", "4"),
        // physics
        ("newton2(m = 10 kg, a = 3 m/s^2)", "F = 30 N"),
        ("kinetic_energy(m = 2 kg, v = 10 m/s)", "KE = 100 J"),
        ("ohm(V = 9 V, R = 3 ohm)", "I = 3 A"),
        ("resistors_parallel(R1 = 6 ohm, R2 = 3 ohm)", "R = 2 ohm"),
        ("weight(m = 1 kg)", "W = 9.80665 N"),
        ("pythagoras(a = 5, b = 12)", "c = 13"),
        (
            "coulomb(q1 = 1e-6 C, q2 = 2e-6 C, r = 3 m)",
            "F ~= 0.0019972337 N",
        ),
        ("thin_lens(u = 30 cm, v = 60 cm)", "f = 0.2 m"),
        // chemistry
        ("molarity(n = 1 mol, V = 2 L)", "c = 0.5 mol/L"),
        ("amount(m = 18 g, M = 18 g/mol)", "n = 1 mol"),
        (
            "density(m = 100 g, V = 50 cm^3) to g/cm^3",
            "rho = 2 g/cm^3",
        ),
        (
            "specific_heat(m = 2 kg, c = 4186 J/kg/K, dT = 10 K)",
            "Q = 83720 J",
        ),
        (
            "ideal_gas(n = 1 mol, T = 273.15 K, P = 1 atm) to L",
            "22.41396",
        ),
        ("boyle(P1 = 100 kPa, V1 = 2 L, P2 = 50 kPa)", "V2"),
        // found in terminal testing
        ("sin(pi/6)", "1/2"),
        ("cos(pi)", "-1"),
        ("sin(30 deg)", "1/2"),
        ("sec(60)", "2"),
        ("integrate(sec(x)^2, x)", "tan(x)"),
        ("integrate(sin(x)^3, x, 0, pi)", "4/3"),
        ("integrate(1/(x^2+2x+5), x)", "atan((x + 1) / 2)"),
        ("integrate(1/(x^2-5x+6), x)", "ln(abs((x - 3) / (x - 2)))"),
        (
            "integrate(x^3/(x^2+1), x)",
            "x^2 / 2 - (1/2)ln(abs(x^2 + 1))",
        ),
        ("integrate(e^(-x), x, 0, oo)", "integral = 1"),
        ("integrate(1/x^2, x, 1, oo)", "integral = 1"),
        ("integrate(1/(x^2+1), x, -oo, oo)", "integral = pi"),
        ("integrate(1/x, x, 1, oo)", "diverges"),
        ("limit(1/x, x, 0, right)", "+infinity"),
        ("limit(1/x, x, 0, left)", "-infinity"),
        ("solve (x+1)/(x-1) = 3", "x = 2"),
        ("solve (x-1)(x+2) < 0", "-2 < x < 1"),
        ("solve v = u + a*t for t", "t = (-u + v) / a"),
        ("molar mass of Ca(OH)2", "74.092"),
        ("255 to hex", "FF"),
        ("0xFF to bin", "11111111"),
        ("12 xor 10", "decimal 6"),
        ("twos(-5, 8)", "11111011"),
        ("bin(10)", "1010"),
        ("integrate(1/sqrt(x^2+4), x)", "ln(abs(x + sqrt(x^2 + 4)))"),
        ("molar_mass(C6H12O6)", "180.156"),
        ("pH(1e-3)", "3"),
        ("5! / (3! 2!)", "10"),
        ("solve s = F/A for A", "A = F / s"),
        ("solve PV = nRT for T", "T = PV / (Rn)"),
        ("solve T = 2*pi*sqrt(L/g) for L", "L = ((T / (2pi))^2)g"),
        ("solve A = pi*r^2 for r", "r = sqrt(A / pi)"),
        ("solve y = x^2; y = x + 2", "x = 2,  y = 4"),
        ("solve x^2 + y^2 = 25; x = 3", "x = 3,  y = -4"),
        ("solve F = m*a for m", "m = F / a"),
        (
            "solve a x^2 + b x + c = 0 for x",
            "(-b + sqrt(-4ac + b^2)) / (2a)",
        ),
        ("sum(1/2^k, k, 0, 10)", "2047/1024"),
        ("factorial(6)", "720"),
        ("choose(10,3)", "120"),
        ("integrate(x/(x^2+1), x)", "ln(abs(x^2 + 1))"),
        ("integrate(sin(x)*cos(x), x)", "sin(x)^2 / 2"),
        ("integrate(2x*e^(x^2), x)", "e^(x^2)"),
        ("integrate(ln(x)/x, x)", "ln(x)^2 / 2"),
        ("integrate(1/(x^2-1), x)", "ln(abs((x - 1) / (x + 1)))"),
        ("integrate(cos(x)*sin(x)^2, x, 0, pi/2)", "1/3"),
        ("taylor(e^x, x, 0, 4)", "x^3 / 6 + x^4 / 24"),
        ("taylor(ln(x), x, 1, 3)", "(x - 1)^3 / 3"),
        ("maclaurin(cos(x), 4)", "1 - x^2 / 2 + x^4 / 24"),
        ("limit(x*ln(x), x, 0)", "0"),
        ("solve log(x) = 2", "x = 100"),
        ("inverse([[2,1],[1,1]])", "[  1  -1 ]"),
        ("5 ft + 3 in", "5.25 ft"),
        ("12 in to cm", "30.48 cm"),
        ("2 kg * 4186 J/(kg*K) * 10 K", "83720 J"),
        ("capacitor_energy(Cp = 100 uF, V = 12 V)", "E = 0.0072 J"),
        ("5 nC + 2 pC", "5.002 nC"),
        ("pressure(F = 100 N, A = 2 m^2)", "P = 50 Pa"),
        ("compound_interest(P = 100, r = 0.1, n = 2)", "A = 121"),
        ("arithmetic_sum(n = 100, a1 = 1, an = 100)", "S = 5050"),
        ("ln(e)", "Answer   1"),
        ("ln(e^3)", "Answer   3"),
        ("sqrt(x) = 3", "x = 9"),
        ("2^x = 8", "x = 3"),
        ("x^2 = 0", "x = 0"),
        ("sin(x) = 1", "x = 90"),
        ("cos(x) = 0.5", "x = 60"),
        ("|x| = 3", "x = 3"),
        ("|x - 2| < 1", "1 < x < 3"),
        ("sum(k, k, 1, 10)", "Answer   55"),
        ("prod(k, k, 1, 5)", "Answer   120"),
        ("convert 5 miles to km", "8.04672 km"),
        ("circle_area(r = 3)", "A = 9pi"),
        ("sphere_volume(r = 2 m)", "V = 32pi/3 m^3"),
        ("500 mL * 0.1 mol/L", "0.05 mol"),
        ("60 mph * 2 h", "120 mi"),
        ("6.022e23 * 2", "1.2044e24"),
        ("integrate(sin(x)^2, x, 0, pi)", "1.5707963268"),
        (
            "combined_gas(P1 = 1 atm, V1 = 2 L, T1 = 300 K, P2 = 2 atm, T2 = 600 K)",
            "V2 = 2 L",
        ),
    ];
    for (input, expected) in table {
        let mut s = session();
        let text = run(&mut s, input);
        assert!(
            text.contains(expected),
            "{input}: no `{expected}` in\n{text}"
        );
        assert!(!text.contains("CHECK FAILED"), "{input}:\n{text}");
    }
}

#[test]
fn stored_names_work_with_units() {
    let mut s = session();
    run(&mut s, "let m = 5 kg");
    run(&mut s, "let a = 2 m/s^2");
    assert!(run(&mut s, "m * a").contains("10 N"));
    // A name straight after a number stays a unit: 5 m is five metres.
    assert!(run(&mut s, "5 m + 2 m").contains("7 m"));
    assert!(run(&mut s, "newton2(m = 2 kg, a = 3 m/s^2)").contains("F = 6 N"));
    assert!(run(&mut s, "/vars").contains("5 kg"));
    run(&mut s, "/vars clear");
    assert!(run(&mut s, "/vars").contains("Nothing is stored"));
    for bad in [
        "let",
        "let x",
        "let = 5",
        "let pi = 3",
        "let sin = 2",
        "let ans = 1",
    ] {
        assert!(matches!(s.handle(bad), Reply::Error(_)), "{bad}");
    }
}

#[test]
fn spoken_and_textbook_forms() {
    let mut s = session();
    for (input, expected) in [
        ("d/dx x^3", "3x^2"),
        ("derivative of x^3", "3x^2"),
        ("integral of x^2 dx", "x^3 / 3 + C"),
        ("factor x^2 - 9", "(x + 3)(x - 3)"),
        ("expand (x + 1)^2", "x^2 + 2x + 1"),
        ("solve x + 1 = 3", "x = 2"),
        ("what is 2+2?", "Answer   4"),
        ("x² - 4 = 0", "x = -2"),
        ("√16", "Answer   4"),
    ] {
        let text = run(&mut s, input);
        assert!(text.contains(expected), "{input}:\n{text}");
    }
}

#[test]
fn ambiguous_division_is_explained_not_guessed() {
    let mut s = session();
    for input in ["6/2(1+2)", "1/2x", "x/2y"] {
        let text = run(&mut s, input);
        assert!(
            text.contains("ambiguous") && text.contains("brackets"),
            "{input}"
        );
    }
    assert!(run(&mut s, "(1/2)x").contains("(1/2)x"));
    assert!(run(&mut s, "1/2 of 50").contains("25"));
}

#[test]
fn nothing_panics_on_strange_input() {
    let inputs = [
        "",
        " ",
        "((((",
        "))))",
        "1 +* 2",
        "sqrt()",
        "diff()",
        "[[1,2],[3]]",
        "1/",
        "!",
        "x=",
        "= 5",
        "∫",
        "1e999999",
        "0x",
        "0b2",
        "2^99999999",
        "99999!",
        "sin()",
        "ncr(-1,2)",
        "gcd(1.5,2)",
        "mod(1,0)",
        "let",
        "let x",
        "ans",
        "/",
        "//",
        "/mode",
        "/nonsense",
        "/examples",
        "😀",
        "\u{0}",
        "1 2 3",
        "x y z",
        "((1))",
        "[[",
        "]]",
        "[[1,2],[3,4]] * [[1,2,3]]",
        "solve()",
        "limit(1/x, x, 0)",
        "integrate(1/x, x, -1, 1)",
        "0^0",
        "0/0",
        "1/0",
        "tan(90)",
        "ln(-1)",
        "(-8)^(1/3)",
        "10^10^10",
        "x^x^x = 5",
        "sin(x) = 2",
        "1 +",
        "+ 1",
        "5 km + 3 s",
        "5 m to s",
        "newton2()",
        "newton2(m = 1 kg)",
        "newton2(z = 1)",
        "ideal_gas(n = 1 mol) to L",
        "d/dx",
        "derivative of",
        "integral of  dx",
        "what is",
        "solve",
        "factor",
        "let m = ",
    ];
    for input in inputs {
        let mut s = session();
        match s.handle(input) {
            Reply::Output(t) | Reply::Error(t) => {
                assert!(!t.contains("internal error"), "{input:?}: {t}");
            }
            _ => {}
        }
    }
}

// ----- randomized exact arithmetic -----

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

/// A random expression with its exact value (`None` when it divides by zero).
fn random_expr(rng: &mut Lcg, depth: u32) -> (String, Option<BigRational>) {
    if depth == 0 || rng.next().is_multiple_of(4) {
        let n = (rng.next() % 19) as i64 - 9;
        let text = if n < 0 {
            format!("({n})")
        } else {
            n.to_string()
        };
        return (text, Some(BigRational::from_integer(BigInt::from(n))));
    }
    let (lt, lv) = random_expr(rng, depth - 1);
    let (rt, rv) = random_expr(rng, depth - 1);
    let op = ["+", "-", "*", "/"][(rng.next() % 4) as usize];
    let value = match (lv, rv) {
        (Some(a), Some(b)) => match op {
            "+" => Some(a + b),
            "-" => Some(a - b),
            "*" => Some(a * b),
            _ if b.is_zero() => None,
            _ => Some(a / b),
        },
        _ => None,
    };
    (format!("({lt} {op} {rt})"), value)
}

#[test]
fn random_arithmetic_matches_exact_evaluation() {
    let mut rng = Lcg(0x5EED);
    let mut checked = 0;
    for _ in 0..400 {
        let (text, expected) = random_expr(&mut rng, 3);
        let Some(expected) = expected else { continue };
        let solution = solve(&text, Context::new(Mode::Solver, true))
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(
            solution.rational_answer(),
            Some(&expected),
            "{text}\n{solution:?}"
        );
        checked += 1;
    }
    assert!(checked > 250, "only {checked} usable expressions");
}
