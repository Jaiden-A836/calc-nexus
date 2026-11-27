//! Worked examples shown by `/examples`. Every line here is run by the test suite, so the
//! examples cannot drift away from what the calculator accepts.

/// One example input and what it shows.
pub struct Example {
    pub input: &'static str,
    pub note: &'static str,
}

/// A group of examples, such as algebra or chemistry.
pub struct Topic {
    pub name: &'static str,
    pub title: &'static str,
    pub intro: &'static str,
    pub items: &'static [Example],
}

const fn ex(input: &'static str, note: &'static str) -> Example {
    Example { input, note }
}

pub static TOPICS: &[Topic] = &[
    Topic {
        name: "basics",
        title: "Everyday arithmetic",
        intro: "Type a sum and press Enter. The working is shown line by line.",
        items: &[
            ex("2 + 3 * 4", "multiplication happens before addition"),
            ex("(2 + 3) * 4", "brackets first"),
            ex("10 / 4", "fractions stay exact: 5/2, and 2.5 is shown too"),
            ex("0.1 + 0.2", "exactly 0.3, with no rounding error"),
            ex("2^10", "powers: 2 to the 10th"),
            ex("17 mod 5", "remainder after dividing (17 % 5 also works)"),
            ex("15% of 850", "a percentage of a number"),
            ex("200 + 10%", "add 10% of 200"),
            ex("1_000_000 / 7", "write big numbers with _ (not commas)"),
            ex("ans * 2", "ans is always the previous answer"),
        ],
    },
    Topic {
        name: "functions",
        title: "Roots, trig, logs and constants",
        intro: "Brackets are optional for one number: sin 30 is the same as sin(30). Angles are degrees (change with /angle rad).",
        items: &[
            ex("sqrt 144", "square root (also √144)"),
            ex("sin 30", "exact for special angles: 1/2"),
            ex("cos(60) + tan(45)", "trigonometry"),
            ex(
                "log(1000)",
                "log base 10 (ln is the natural log, log2 is base 2)",
            ),
            ex("5!", "factorial"),
            ex("5 choose 2", "combinations (npr(5, 2) for permutations)"),
            ex("sqrt(2)", "stays exact, then shows the decimal"),
            ex("2 pi", "pi and e are built in"),
            ex("(3 + 4i) * (1 - 2i)", "complex numbers use i"),
            ex(
                "gcd(12, 18)",
                "greatest common divisor (lcm for the least common multiple)",
            ),
            ex("round(3.14159, 2)", "round to 2 decimal places"),
            ex("0xFF + 0b101", "hex and binary numbers"),
        ],
    },
    Topic {
        name: "algebra",
        title: "Equations and algebra",
        intro: "Just type the equation. The unknown is found for you.",
        items: &[
            ex("3x + 5 = 20", "a linear equation"),
            ex("x^2 - 5x + 6 = 0", "a quadratic equation"),
            ex("x^3 - 6x^2 + 11x - 6 = 0", "higher powers"),
            ex("2^x = 32", "an unknown in the exponent"),
            ex("x + y = 10; x - y = 2", "two equations, separated by ;"),
            ex("2x + 3 < 7", "an inequality"),
            ex("factor(x^2 - 9)", "factor an expression"),
            ex("expand((x + 2)(x - 3))", "multiply out brackets"),
            ex("simplify((x^2 - 1)/(x - 1))", "tidy up an expression"),
            ex("solve x + 1 = 3", "you may start with the word solve"),
        ],
    },
    Topic {
        name: "calculus",
        title: "Calculus",
        intro: "Derivatives, integrals and limits, with the rule used at each step.",
        items: &[
            ex("diff(x^3 + 2x, x)", "derivative with respect to x"),
            ex("derivative of x^3", "the same, in words"),
            ex("d/dx sin(x)", "or written like a textbook"),
            ex("integrate(x^2, x)", "indefinite integral"),
            ex(
                "integrate(sin(x), x, 0, pi)",
                "definite integral from 0 to pi",
            ),
            ex("limit(sin(x)/x, x, 0)", "limit as x goes to 0"),
        ],
    },
    Topic {
        name: "matrices",
        title: "Matrices and vectors",
        intro: "Write a matrix as [[row], [row]]. Store one with a name, such as A = [[1, 2], [3, 4]].",
        items: &[
            ex("[[1, 2], [3, 4]] * [[0, 1], [1, 0]]", "multiply matrices"),
            ex("det([[1, 2], [3, 4]])", "determinant"),
            ex("inv([[1, 2], [3, 4]])", "inverse"),
            ex("eigenvalues([[2, 0], [0, 3]])", "eigenvalues"),
            ex("A = [[1, 2], [3, 4]]", "store a matrix (see /vars)"),
            ex("A^2", "use it later"),
            ex("dot([1, 2, 3], [4, 5, 6])", "dot product"),
            ex("cross([1, 0, 0], [0, 1, 0])", "cross product"),
        ],
    },
    Topic {
        name: "units",
        title: "Units and conversions",
        intro: "Put a unit after a number. Units are checked, so 5 m + 3 s is an error.",
        items: &[
            ex("5 km to m", "convert (or: in)"),
            ex("60 mph to m/s", "speed"),
            ex("100 degC to degF", "temperature"),
            ex("5 km + 300 m", "different units can be added"),
            ex("10 N / 5 kg", "units combine: the answer is in m/s^2"),
            ex("convert(1 atm, Pa)", "pressure"),
        ],
    },
    Topic {
        name: "physics",
        title: "Physics",
        intro: "Give every value you know; leave out the one you want. /formulas lists them all.",
        items: &[
            ex(
                "newton2(m = 5 kg, a = 2 m/s^2)",
                "force from mass and acceleration",
            ),
            ex(
                "newton2(m = 5 kg, F = 10 N)",
                "or find the acceleration instead",
            ),
            ex("kinetic_energy(m = 2 kg, v = 3 m/s)", "kinetic energy"),
            ex(
                "velocity(u = 0 m/s, a = 9.8 m/s^2, t = 3 s)",
                "final velocity",
            ),
            ex("freefall_height(t = 2 s)", "gravity is filled in for you"),
            ex(
                "ohm(V = 12 V, R = 4 ohm)",
                "current from voltage and resistance",
            ),
            ex(
                "coulomb(q1 = 1e-6 C, q2 = 2e-6 C, r = 3 m)",
                "force between two charges",
            ),
            ex("pendulum(L = 1 m)", "period of a pendulum"),
            ex("let m = 5 kg", "remember a value under a name"),
            ex("let a = 2 m/s^2", "and another"),
            ex("m * a", "then use the names (/vars lists them)"),
        ],
    },
    Topic {
        name: "chemistry",
        title: "Chemistry",
        intro: "Add `to L` (or any unit) after a formula to get the answer in that unit.",
        items: &[
            ex(
                "ideal_gas(n = 1 mol, T = 273.15 K, P = 1 atm) to L",
                "gas volume at STP: 22.4 L",
            ),
            ex(
                "molarity(n = 0.5 mol, V = 250 mL)",
                "concentration in mol/L",
            ),
            ex("amount(m = 36 g, M = 18 g/mol)", "moles from mass"),
            ex(
                "dilution(c1 = 2 mol/L, V1 = 50 mL, c2 = 0.5 mol/L)",
                "volume after diluting",
            ),
            ex("density(m = 27 g, V = 10 cm^3)", "density"),
            ex(
                "boyle(P1 = 100 kPa, V1 = 2 L, P2 = 50 kPa)",
                "pressure and volume at constant temperature",
            ),
            ex(
                "specific_heat(m = 2 kg, c = 4186 J/kg/K, dT = 10 K)",
                "heat to warm water",
            ),
            ex("-log10(0.001)", "pH of a 0.001 mol/L acid"),
            ex("6.022e23 * 2", "scientific notation"),
        ],
    },
    Topic {
        name: "stats",
        title: "Statistics",
        intro: "List the numbers inside the brackets.",
        items: &[
            ex("mean(1, 2, 3, 4)", "average"),
            ex("median(3, 1, 2)", "middle value"),
            ex(
                "stdev(2, 4, 4, 4, 5, 5, 7, 9)",
                "sample standard deviation (stdevp for a population)",
            ),
            ex("sum(1, 2, 3)", "total, count and mean"),
        ],
    },
    Topic {
        name: "geometry",
        title: "Geometry",
        intro: "Same pattern as physics: give what you know, leave out what you want.",
        items: &[
            ex("circle_area(r = 3 m)", "area of a circle"),
            ex(
                "pythagoras(a = 3, b = 4)",
                "the third side of a right triangle",
            ),
            ex("sphere_volume(r = 2 cm)", "volume of a sphere"),
            ex(
                "heron(a = 3, b = 4, c = 5)",
                "triangle area from three sides",
            ),
        ],
    },
];

/// The topic named `name` (case-insensitive, plural or prefix allowed).
pub fn find(name: &str) -> Option<&'static Topic> {
    let name = name.trim().to_ascii_lowercase();
    TOPICS
        .iter()
        .find(|t| t.name == name)
        .or_else(|| {
            TOPICS
                .iter()
                .find(|t| name.len() >= 3 && t.name.starts_with(&name))
        })
        .or_else(|| match name.as_str() {
            "math" | "arithmetic" | "numbers" => find("basics"),
            "trig" | "trigonometry" | "scientific" => find("functions"),
            "equations" | "solve" | "solver" => find("algebra"),
            "derivatives" | "integrals" | "limits" => find("calculus"),
            "vectors" | "matrix" => find("matrices"),
            "conversion" | "conversions" | "unit" => find("units"),
            "mechanics" | "electricity" | "motion" => find("physics"),
            "chem" | "gas" => find("chemistry"),
            "statistics" | "stat" => find("stats"),
            _ => None,
        })
}
