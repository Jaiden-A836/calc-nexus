//! End-to-end tests of Solver mode through a session, as a user would type.

use calc_nexus::config::Settings;
use calc_nexus::session::{Reply, Session};
use calc_nexus::terminal::Capabilities;

fn solver() -> Session {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    s.handle("/mode solver");
    s
}

fn out(s: &mut Session, line: &str) -> String {
    match s.handle(line) {
        Reply::Output(text) => text,
        other => panic!("`{line}` gave {other:?}"),
    }
}

/// The answer block of a result: the lines after `ANSWER`, or after an inline `Answer`.
fn ans(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.trim() == "ANSWER")
        .map(|i| i + 1)
        .or_else(|| {
            lines
                .iter()
                .position(|l| l.trim_start().starts_with("Answer "))
        });
    let Some(start) = start else {
        return String::new();
    };
    let mut out = Vec::new();
    for (i, line) in lines[start..].iter().enumerate() {
        if line.trim().is_empty() {
            break;
        }
        let line = if i == 0 {
            line.trim_start().strip_prefix("Answer").unwrap_or(line)
        } else {
            line
        };
        out.push(line.trim().to_string());
    }
    out.join("\n")
}

fn err(s: &mut Session, line: &str) -> String {
    match s.handle(line) {
        Reply::Error(text) => text,
        other => panic!("`{line}` should fail but gave {other:?}"),
    }
}

#[test]
fn linear_equation_matches_the_specified_layout() {
    let text = out(&mut solver(), "2(x + 3) = 14");
    let expected = [
        "  Solve for x",
        "  2(x + 3) = 14",
        "  Step 1   Divide both sides by 2",
        "           x + 3 = 14 / 2",
        "  Step 3   Subtract 3 from both sides",
        "           x + 3 - 3 = 7 - 3",
        "  ANSWER\n  x = 4",
        "  Verification",
        "  2(4 + 3) = 14",
        "  14 = 14 OK",
    ];
    for line in expected {
        assert!(text.contains(line), "missing `{line}` in:\n{text}");
    }
    assert!(text.contains("---"), "the answer is set apart by a rule");
    assert!(text.contains("OK verified"));
}

#[test]
fn working_has_no_step_limit() {
    // (x + 1)^8 needs many separate distributions; every one is shown.
    let text = out(&mut solver(), "expand((x + 1)^6)");
    let steps = text
        .lines()
        .filter(|l| l.trim_start().starts_with("Step "))
        .count();
    assert!(steps > 30, "only {steps} steps");
    assert!(
        ans(&text).contains("x^6 + 6x^5 + 15x^4 + 20x^3 + 15x^2 + 6x + 1"),
        "{text}"
    );
}

#[test]
fn quadratics_systems_and_factoring() {
    let mut s = solver();
    let text = out(&mut s, "x^2 - 5x + 6 = 0");
    assert!(ans(&text).contains("x = 2\nx = 3"), "{text}");
    assert!(text.contains("Compute the discriminant"));
    let text = out(&mut s, "x + y = 5; x - y = 1");
    assert!(ans(&text).contains("x = 3\ny = 2"), "{text}");
    assert!(text.contains("R2 -> R2 - R1"));
    let text = out(&mut s, "factor(x^2 + 5x + 6)");
    assert!(ans(&text).contains("(x + 2)(x + 3)"), "{text}");
}

#[test]
fn matrices_are_stored_and_reused() {
    let mut s = solver();
    let text = out(&mut s, "A = [[2, 1], [1, 1]]");
    assert!(text.contains("Stored as A"));
    assert!(out(&mut s, "/vars").contains("A"));
    let text = out(&mut s, "det(A)");
    assert!(ans(&text).contains("1"), "{text}");
    let text = out(&mut s, "inv(A)");
    assert!(
        text.contains("[  1  -1 ]") && text.contains("[ -1   2 ]"),
        "{text}"
    );
    assert!(text.contains("R1 -> R1 / 2"));
    let text = out(&mut s, "A * A");
    assert!(text.contains("2 * 2 + 1 * 1"), "{text}");
    assert!(text.contains("[ 5  3 ]"), "{text}");
    let text = out(&mut s, "linsolve(A, [3, 2])");
    assert!(text.contains("[1, 1]"), "{text}");
    assert!(err(&mut s, "inv([[1, 2], [2, 4]])").contains("singular"));
}

#[test]
fn vectors() {
    let mut s = solver();
    assert!(ans(&out(&mut s, "cross([1, 0, 0], [0, 1, 0])")).contains("[0, 0, 1]"));
    assert!(ans(&out(&mut s, "dot([1, 2, 3], [4, 5, 6])")).contains("32"));
    let text = out(&mut s, "mag([1, 2, 3])");
    assert!(
        text.contains("sqrt(14)") && text.contains("(exact)") && text.contains("~= 3.7416573868"),
        "{text}"
    );
}

#[test]
fn calculus_distinguishes_exact_and_numerical() {
    let mut s = solver();
    let text = out(&mut s, "diff(x^2 sin(x), x)");
    assert!(text.contains("Product rule"), "{text}");
    assert!(ans(&text).contains("2x * sin(x) + x^2 * cos(x)"), "{text}");
    let text = out(&mut s, "integrate(3x^2 + 2x, x)");
    assert!(ans(&text).contains("x^3 + x^2 + C"), "{text}");
    assert!(text.contains("OK verified"), "{text}");
    let text = out(&mut s, "integrate(x^2, x, 0, 3)");
    assert!(ans(&text).contains("9"), "{text}");
    // No closed form: a labelled numerical approximation.
    let text = out(&mut s, "integrate(e^(x^2), x, 0, 1)");
    assert!(
        text.contains("(approximation)") && text.contains("Numerical approximation"),
        "{text}"
    );
    assert!(text.contains("approximately checked"), "{text}");
    let text = out(&mut s, "limit(sin(x)/x, x, 0)");
    assert!(
        text.contains("L'Hopital") && ans(&text).contains("1"),
        "{text}"
    );
}

#[test]
fn units_and_physics() {
    let mut s = solver();
    assert!(ans(&out(&mut s, "5 km to m")).contains("5000 m"));
    assert!(ans(&out(&mut s, "5 km + 300 m")).contains("5.3 km"));
    assert!(err(&mut s, "5 m + 3 s").contains("cannot add length (m) and time (s)"));
    assert!(err(&mut s, "5 kg to m").contains("mass"));
    let text = out(&mut s, "newton2(m = 5 kg, a = 2 m/s^2)");
    for part in [
        "Formula",
        "Givens",
        "Find",
        "Substitute the given values",
        "F = 5 kg * (2 m/s^2)",
        "ANSWER\n  F = 10 N",
    ] {
        assert!(text.contains(part), "missing `{part}`:\n{text}");
    }
    let text = out(&mut s, "kinetic_energy(m = 2 kg, v = 36 km/h)");
    assert!(ans(&text).contains("KE = 100 J"), "{text}");
    let text = out(&mut s, "dim(5 km / 2 h)");
    assert!(text.contains("velocity"), "{text}");
    assert!(err(&mut s, "newton2(m = 5 m, a = 2 m/s^2)").contains("must be a mass"));
}

#[test]
fn statistics_and_geometry() {
    let mut s = solver();
    assert!(ans(&out(&mut s, "mean(2, 4, 4, 4, 5, 5, 7, 9)")).contains("5"));
    assert!(ans(&out(&mut s, "stdevp(2, 4, 4, 4, 5, 5, 7, 9)")).contains("2"));
    assert!(ans(&out(&mut s, "median(1, 3, 2)")).contains("2"));
    let text = out(&mut s, "circle_area(r = 3 m)");
    assert!(
        text.contains("A ~= 28.2743338823 m^2") && text.contains("(approximation)"),
        "{text}"
    );
    assert!(ans(&out(&mut s, "pythagoras(a = 3, b = 4)")).contains("c = 5"));
}

#[test]
fn auto_controls_convenience_not_capability() {
    let mut s = solver();
    assert!(ans(&out(&mut s, "2x + 3x")).contains("5x"));
    assert!(ans(&out(&mut s, "5 km in m")).contains("5000 m"));
    s.handle("/auto off");
    // Explicit syntax still works with Auto off...
    assert!(ans(&out(&mut s, "simplify(2*x + 3*x)")).contains("5x"));
    assert!(ans(&out(&mut s, "convert(5 km, m)")).contains("5000 m"));
    // ...but shorthand is not guessed.
    assert!(err(&mut s, "2x + 3x").contains("Auto is OFF"));
    assert!(matches!(s.handle("5 km in m"), Reply::Error(_)));
}

#[test]
fn modes_gate_capabilities_with_helpful_errors() {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    s.handle("/mode simple");
    for (input, needs) in [
        ("sqrt(4)", "Scientific"),
        ("5 km to m", "Solver"),
        ("x + 1", "Solver"),
        ("det([[1]])", "Solver"),
        ("2x = 4", "Solver"),
    ] {
        let text = err(&mut s, input);
        assert!(
            text.contains(&format!("requires {needs} mode")),
            "{input}: {text}"
        );
    }
    // Ratios and proportions belong to Simple mode.
    assert!(ans(&out(&mut s, "3:4 = x:20")).contains("x = 15"));
    assert!(ans(&out(&mut s, "12:8")).contains("3 : 2"));
}

#[test]
fn verification_is_honest_about_approximations() {
    let mut s = solver();
    s.handle("/angle radians");
    let text = out(&mut s, "solve(cos(x) = x)");
    assert!(text.contains("approximately checked"), "{text}");
    let text = out(&mut s, "x^3 - 2 = 0");
    assert!(text.contains("approximately checked"), "{text}");
    let text = out(&mut s, "x^2 - 2 = 0");
    assert!(
        text.contains("OK verified"),
        "exact radical roots are verified exactly:\n{text}"
    );
}

#[test]
fn history_survives_solver_commands_and_replays() {
    let mut s = solver();
    out(&mut s, "factor(x^2 - 1)");
    out(&mut s, "2x + 4 = 10");
    assert_eq!(s.history().len(), 2);
    let text = out(&mut s, "/history 2");
    assert!(ans(&text).contains("x = 3"), "{text}");
}

#[test]
fn unicode_output_uses_math_symbols() {
    let mut s = Session::new(
        Settings::default(),
        None,
        Capabilities {
            unicode: true,
            ..Capabilities::PLAIN
        },
    );
    s.handle("/mode solver");
    let text = out(&mut s, "x^2 - 2 = 0");
    assert!(
        text.contains('√') && text.contains('±') || text.contains("x = √2"),
        "{text}"
    );
    assert!(text.contains('─'));
    let text = out(&mut s, "det([[1, 2], [3, 4]])");
    assert!(text.contains("−2"), "{text}");
}

// ----- Stage 4 audit regressions -------------------------------------------------

#[test]
fn improper_integrals_are_rejected_not_evaluated_to_zero() {
    let mut s = solver();
    for line in [
        "integrate(1/x, x, -1, 1)",
        "integrate(1/(x - 0.3), x, -1, 1)",
        "integrate(tan(x), x, 0, 3)",
    ] {
        assert!(err(&mut s, line).contains("improper"), "{line}");
    }
    assert!(ans(&out(&mut s, "integrate(1/x, x, 1, 2)")).contains("ln(2)"));
}

#[test]
fn equations_undefined_everywhere_are_errors() {
    let mut s = solver();
    assert!(err(&mut s, "x/0 = 1").contains("undefined"));
}

#[test]
fn numerical_roots_land_exactly_on_sample_points() {
    let mut s = solver();
    assert!(out(&mut s, "sin(x) = 0.5").contains("x = 30"));
    assert!(out(&mut s, "sin(x) = 1").contains("x = 90"));
    assert_eq!(ans(&out(&mut s, "sqrt(x) = 3")), "x = 9");
}

#[test]
fn complex_roots_are_written_plainly() {
    let mut s = solver();
    assert!(out(&mut s, "x^2 + 1 = 0").contains("x = +- i"));
}

#[test]
fn determinant_check_uses_a_different_method_than_the_working() {
    let mut s = solver();
    let text = out(&mut s, "det([[1,2,3],[4,5,6],[7,8,10]])");
    assert_eq!(ans(&text), "-3");
    assert!(text.contains("Gaussian elimination"));
}

#[test]
fn unknown_units_in_a_conversion_are_errors() {
    let mut s = solver();
    assert!(err(&mut s, "5 foo to m").contains("not a known unit"));
    assert!(err(&mut s, "5 m to s").contains("length (m) to time (s)"));
}

#[test]
fn function_names_are_not_run_into_a_leading_number() {
    let mut s = solver();
    let text = out(&mut s, "cbrt(27) * root(27, 3)");
    assert!(text.contains("3 * root(27, 3)"));
}

#[test]
fn rational_expressions_cancel_common_factors() {
    let mut s = solver();
    for (input, answer) in [
        ("(x^2 - 1)/(x - 1)", "x + 1"),
        ("(x^2 - 4)/(x^2 - x - 2)", "(x + 2) / (x + 1)"),
        ("(2x + 4)/(x + 2)", "2"),
        ("(x^3 - x)/x^2", "((x + 1)(x - 1)) / x"),
        ("(x + 1)/(x^2 - 1)", "1 / (x - 1)"),
    ] {
        let text = out(&mut s, input);
        assert_eq!(ans(&text), answer, "{input}");
        assert!(text.contains("Cancel the common factor"), "{input}");
        assert!(text.contains("cross-multiplying"), "{input}");
        assert!(text.contains("undefined where"), "{input}");
    }
    // Nothing shared: the ordinary simplifier handles it.
    assert!(!out(&mut s, "(x + 1)/(x + 2)").contains("Cancel the common factor"));
}

fn scientific() -> Session {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    s.handle("/mode scientific");
    s
}

#[test]
fn square_roots_keep_exact_surd_form() {
    let mut s = scientific();
    for (input, exact) in [
        ("sqrt(8)", "2sqrt(2)"),
        ("sqrt(12) + sqrt(3)", "3sqrt(3)"),
        ("sqrt(18) * 2", "6sqrt(2)"),
        ("sqrt(50) / 5", "sqrt(2)"),
        ("sqrt(8) - sqrt(2)", "sqrt(2)"),
        ("sqrt(1/2)", "(1/2)sqrt(2)"),
    ] {
        let text = out(&mut s, input);
        assert!(ans(&text).starts_with(exact), "{input}: {}", ans(&text));
        assert!(text.contains("(exact)"), "{input}");
    }
    for (input, value) in [
        ("sqrt(2)^2", "2"),
        ("sqrt(2) * sqrt(2)", "2"),
        ("sqrt(8) * sqrt(2)", "4"),
        ("sqrt(8) / sqrt(2)", "2"),
    ] {
        assert_eq!(
            ans(&out(&mut s, input)).lines().next(),
            Some(value),
            "{input}"
        );
    }
    // Unlike surds are approximated and labelled, not combined.
    let text = out(&mut s, "sqrt(3) + sqrt(2)");
    assert!(text.contains("approximation"));
}

#[test]
fn units_can_be_defined_and_removed_while_running() {
    let mut s = solver();
    assert!(err(&mut s, "2 itfathom to m").contains("not a known unit"));
    assert!(out(&mut s, "/unit itfathom, itfathoms = 1.8288 m").contains("Unit defined"));
    assert!(ans(&out(&mut s, "2 itfathom to m")).starts_with("3.6576 m"));
    assert!(out(&mut s, "/units").contains("itfathoms"));
    assert!(err(&mut s, "/unit itfathom = 2 m").contains("already a unit"));
    assert!(err(&mut s, "/unit m = 2 ft").contains("already a unit"));
    assert!(out(&mut s, "/unit remove itfathom").contains("removed"));
    assert!(err(&mut s, "/unit remove itfathom").contains("not a unit you defined"));
    assert!(err(&mut s, "/unit remove m").contains("built-in"));
    assert!(err(&mut s, "/unit nonsense").contains("expects names and a value"));
}

#[test]
fn roots_of_derived_units_use_si_base_units() {
    let mut s = solver();
    // r from F = G m1 m2 / r^2 takes the root of m^3*kg/(s^2*N), which is m^2.
    let text = out(
        &mut s,
        "gravitation(F = 686 N, m1 = 5.97e24 kg, m2 = 70 kg)",
    );
    assert!(ans(&text).contains("6376421.09"), "{}", ans(&text));
    assert!(ans(&text).contains(" m"));
}

#[test]
fn inequalities_give_intervals() {
    let mut s = solver();
    for (input, inequality, interval) in [
        ("2x + 3 < 7", "x < 2", "(-inf, 2)"),
        ("-5x + 3 >= 18", "x <= -3", "(-inf, -3]"),
        ("x^2 - 5x + 6 > 0", "x < 2 or x > 3", "(-inf, 2) U (3, inf)"),
        ("x^2 - 5x + 6 <= 0", "2 <= x <= 3", "[2, 3]"),
        (
            "x^3 - 6x^2 + 11x - 6 >= 0",
            "1 <= x <= 2 or x >= 3",
            "[1, 2] U [3, inf)",
        ),
        ("(x - 1)^2 > 0", "x < 1 or x > 1", "(-inf, 1) U (1, inf)"),
        ("x^2 <= 0", "x = 0", "{0}"),
        ("x <= x^2", "x <= 0 or x >= 1", "(-inf, 0] U [1, inf)"),
        ("x^2 + 1 > 0", "x can be any real number", "(-inf, inf)"),
        ("x^2 + 1 < 0", "No real value", "(no real solutions)"),
        ("3x + 1 > 3x + 5", "No real value", "(no real solutions)"),
        ("3x + 1 < 3x + 5", "x can be any real number", "(-inf, inf)"),
    ] {
        let text = out(&mut s, input);
        let answer = ans(&text);
        assert!(answer.starts_with(inequality), "{input}: {answer}");
        assert!(answer.contains(interval), "{input}: {answer}");
        assert!(text.contains("Verification"), "{input}");
    }
}

#[test]
fn dividing_by_a_negative_number_flips_the_sign_in_the_working() {
    let mut s = solver();
    let text = out(&mut s, "-5x + 3 >= 18");
    assert!(text.contains("It is negative, so the inequality sign flips"));
    let positive = out(&mut s, "5x + 3 >= 18");
    assert!(!positive.contains("flips"));
    assert!(ans(&positive).starts_with("x >= 3"));
}

#[test]
fn irrational_boundaries_stay_exact() {
    let mut s = solver();
    let answer = ans(&out(&mut s, "x^2 - 2 > 0"));
    assert!(answer.contains("sqrt(2)"), "{answer}");
}

#[test]
fn non_polynomial_inequalities_are_numerical_and_labelled() {
    let mut s = solver();
    let text = out(&mut s, "1/x > 2");
    assert!(ans(&text).starts_with("0 < x < 0.5"), "{}", ans(&text));
    assert!(text.contains("Numerical solution"));
    assert!(text.contains("approximately checked"));
    // A poles-and-range case says where the search stopped.
    let both = out(&mut s, "1/x < 2");
    assert!(ans(&both).contains("-50*"));
    assert!(both.contains("trailing asterisk"));
}

#[test]
fn inequality_errors_are_clear() {
    let mut s = solver();
    assert!(err(&mut s, "x < y").contains("several unknowns"));
    assert!(err(&mut s, "1 < x < 5").contains("two inequalities"));
    assert!(err(&mut s, "2 < 3").contains("no unknown"));
    let mut sci = Session::new(Settings::default(), None, Capabilities::PLAIN);
    sci.handle("/mode scientific");
    assert!(err(&mut sci, "x < 2").contains("Solver mode"));
    assert_eq!(
        ans(&out(&mut s, "solve(x^2 < 4)")).lines().next(),
        Some("-2 < x < 2")
    );
}

#[test]
fn eigenvalues_and_eigenvectors() {
    let mut s = solver();
    let text = out(&mut s, "eigenvectors([[2,1],[1,2]])");
    let answer = ans(&text);
    assert!(
        answer.contains("lambda = 1") || answer.contains("λ = 1"),
        "{answer}"
    );
    assert!(answer.contains("[-1, 1]"), "{answer}");
    assert!(answer.contains("[1, 1]"), "{answer}");
    assert!(text.contains("A v ="));
    // Repeated eigenvalue with a full set of eigenvectors, and a defective one.
    let diag = ans(&out(&mut s, "eigenvectors([[2,0],[0,2]])"));
    assert!(
        diag.contains("multiplicity 2") && diag.contains("v2"),
        "{diag}"
    );
    let defective = out(&mut s, "eigenvectors([[1,1],[0,1]])");
    assert!(
        defective
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .contains("not diagonalizable")
    );
    // Irrational and complex eigenvalues.
    let surd = ans(&out(&mut s, "eigenvalues([[1,2],[3,4]])"));
    assert!(surd.contains("sqrt(33)"), "{surd}");
    let rotation = out(&mut s, "eigenvalues([[0,-1],[1,0]])");
    assert!(ans(&rotation).contains("No real eigenvalues"));
    assert!(rotation.contains("complex"));
    // Numerical eigenvalues of a 3 x 3 are approximations that still add up to the trace.
    let numeric = out(&mut s, "eigenvalues([[1,2,3],[4,5,6],[7,8,10]])");
    assert!(numeric.contains("approximation"));
    assert!(numeric.contains("add up to the trace"));
    assert!(err(&mut s, "eigenvalues([[1,2,3],[4,5,6]])").contains("square"));
}

fn complex_answer(s: &mut Session, input: &str) -> String {
    ans(&out(s, input)).lines().next().unwrap_or("").to_string()
}

#[test]
fn complex_arithmetic_is_exact() {
    let mut s = scientific();
    for (input, answer) in [
        ("(3 + 4i)(1 - 2i)", "11 - 2i"),
        ("(3 + 4i)/(1 - 2i)", "-1 + 2i"),
        ("(3 + 4i) + (1 - 2i)", "4 + 2i"),
        ("(3 + 4i) - (1 - 2i)", "2 + 6i"),
        ("i^2", "-1"),
        ("i^7", "-i"),
        ("i^100", "1"),
        ("(1 + i)^8", "16"),
        ("(1 + 2i)^-2", "-3/25 - (4/25)i"),
        ("1/i", "-i"),
        ("abs(3 + 4i)", "5"),
        ("conj(2 - 3i)", "2 + 3i"),
        ("re(2 + 5i)", "2"),
        ("im(2 + 5i)", "5"),
        ("sqrt(-4)", "2i"),
        ("sqrt(3 + 4i)", "2 + i"),
        ("sqrt(-3 - 4i)", "1 - 2i"),
        ("2(1 + i)(1 - i)", "4"),
    ] {
        assert_eq!(complex_answer(&mut s, input), answer, "{input}");
        assert!(out(&mut s, input).contains("verified"), "{input}");
    }
}

#[test]
fn complex_functions_are_approximate_and_labelled() {
    let mut s = scientific();
    let text = out(&mut s, "e^(i*pi)");
    assert!(ans(&text).contains("-1"), "{}", ans(&text));
    assert!(text.contains("approximation"));
    assert!(text.contains("approximately checked"));
    let log = out(&mut s, "ln(-1)");
    assert!(ans(&log).starts_with("3.14159265"), "{}", ans(&log));
    assert!(log.contains("worked out with complex numbers"));
    assert!(complex_answer(&mut s, "arg(1 + i)").contains("45"));
}

#[test]
fn complex_numbers_report_polar_form_and_limits() {
    let mut s = scientific();
    assert!(out(&mut s, "3 + 4i").contains("modulus 5"));
    assert!(err(&mut s, "x + i").contains("unknown"));
    assert!(err(&mut s, "(1 + i)/0").contains("division by zero"));
    assert!(err(&mut s, "0^i").contains("zero raised"));
    assert!(err(&mut s, "solve(x + i = 0)").contains("not supported yet"));
    let mut simple = Session::new(Settings::default(), None, Capabilities::PLAIN);
    simple.handle("/mode simple");
    assert!(err(&mut simple, "3 + 4i").contains("Scientific mode"));
    let mut off = scientific();
    off.handle("/auto off");
    assert!(err(&mut off, "sqrt(-4)").contains("complex numbers"));
}

#[test]
fn complex_quadratic_roots_are_simplified() {
    let mut s = solver();
    let text = out(&mut s, "x^2 + 2x + 5 = 0");
    assert!(text.contains("Complex solutions: x = -1 +- 2i"), "{text}");
    let eig = out(&mut s, "eigenvalues([[0,-1],[1,0]])");
    assert!(
        eig.contains("Complex solutions: lambda = +- i") || eig.contains("λ = +- i"),
        "{eig}"
    );
}
