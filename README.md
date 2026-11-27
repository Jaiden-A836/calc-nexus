# Calc-Nexus

A lightweight, Rust-powered terminal calculator built for far more than basic
arithmetic. Every calculation shows clear, line-by-line working and a distinct
answer, and every result is checked by an independent method.

**Lost for a symbol or name?** `/ref` explains what things mean and how to type them: `/ref pi`, `/ref √`, `/ref hypot`.

**New here?** Run `calc-nexus`, type `/examples`, and copy a line. The [guide](docs/GUIDE.md)
walks through it in ten minutes, with no syntax to learn first.

```text
  CALC-NEXUS  v0.1.0
  ──────────────────────────────────────
  Mode       Simple
  Auto       ON
  Precision  10 decimal places
  Angle      degrees

  Enter an expression, or /help for commands and examples.

calc [simple]> /mode solver
  Mode: Solver - algebra, matrices, calculus, physics, units

calc [solver, deg]> 2(x + 3) = 14

  Solve for x

  2(x + 3) = 14

  Step 1   Divide both sides by 2
           x + 3 = 14 ÷ 2

  Step 2   Right side: 14 ÷ 2 = 7
           x + 3 = 7

  Step 3   Subtract 3 from both sides
           x + 3 − 3 = 7 − 3

  Step 4   Left side: Combine the numbers: 3 − 3 = 0
           x = 7 − 3

  Step 5   Right side: 7 − 3 = 4
           x = 4

  ──────────────────────────────────────
  ANSWER
  x = 4

  Verification
  ✓ verified - substituting each solution into the original equation gives left side = right side exactly (1 checked)
  2(4 + 3) = 14
  14 = 14 ✓
```

## Features

- **Exact arithmetic.** Big rationals: `0.1 + 0.2` is exactly `0.3`, `1/3` stays `1/3`, and irrational values such as `sqrt(2)` or `pi` stay symbolic until approximated in a labelled step.
- **Working you can copy.** One operation per line, as many lines as the problem needs, answer set apart. Working is generated from the operations actually performed, never reconstructed from the answer.
- **Honest verification.** Each result is re-checked by an independent method (inverse operations, substitution, matrix identities, dimension checks, numerical cross-checks). The check line says `verified`, `approximately checked`, `not independently verified`, or `CHECK FAILED`.
- **Units.** Quantities such as `5 km`, `36 km/h`, `10 N / 5 kg` are carried through the working, converted exactly, and rejected when dimensions do not match.
- **Hybrid CLI.** A persistent prompt in normal terminal scrollback, with history, tab completion, and persisted settings. No fullscreen UI.
- **Auto.** A small, deterministic set of conveniences (`20% of 50`, `200 + 10%`, `2x`, `5 km to m`, mode suggestions). Auto OFF disables interpretation only; explicit forms still work and arithmetic never changes.
- Industrial Forge theme from the shared [forge-ui](https://github.com/Jaiden-A836/forge-ui) palette, with fallbacks for limited color and Unicode terminals.

## Modes

The default is Solver, which allows everything. Smaller modes exist for a simpler calculator.

| Mode | What it does |
|---|---|
| Simple | Arithmetic, precedence, parentheses, decimals, fractions, percentages (`15% of 850`), ratios and proportions (`12:8`, `3:4 = x:20`), powers, remainders (`17 mod 5`, `17 % 5`), `gcd`, `lcm`, `abs`, `round`, `floor`, `ceil`, `min`, `max` |
| Scientific | Everything in Simple, plus roots, exponentials, logarithms, trigonometry and inverse trigonometry (degrees or radians), `pi` and `e`, factorials, `ncr`/`npr` (`5 choose 2`), scientific notation, exact special values, complex numbers (`(3+4i)(1-2i)`, `sqrt(-4)`, `abs(3+4i)`, `conj`, `re`, `im`, `arg`, `e^(i*pi)`) |
| Solver | Everything in Scientific, plus the disciplines below |

### Solver disciplines

| Area | Commands and examples |
|---|---|
| Algebra | `simplify(...)`, `expand((x+1)^3)`, `factor(x^2 - 9)`; linear, quadratic, higher-degree and transcendental equations: `2(x+3) = 14`, `x^2 - 5x + 6 = 0`, `solve(cos(x) = x)`; linear systems: `x + y = 3; x - y = 1`; inequalities: `2x + 3 < 7`, `x^2 - 5x + 6 > 0` (answered as `x < 2 or x > 3` and as intervals `(−∞, 2) ∪ (3, ∞)`) |
| Matrices | `[[1,2],[3,4]] * [[5,6],[7,8]]`, `det`, `inv`, `transpose`, `rref`, `ref`, `rank`, `trace`, `identity(n)`, `linsolve(A, b)`, `eigenvalues(A)`, `eigenvectors(A)`, `M^n`; store with `A = [[1, 2], [3, 4]]` |
| Vectors | `+`, `-`, scalar multiples, `dot`, `cross`, `mag`, `unit`, `angle`, `proj` |
| Calculus | `diff(f, x)`, `diff(f, x, n)`, `integrate(f, x)`, `integrate(f, x, a, b)`, `limit(f, x, a)` (also `oo`, `left`, `right`) |
| Physics | Formula library with givens, substitution and units: `newton2(m = 5 kg, a = 2 m/s^2)`, `kinetic_energy(...)`, `ohm(...)`, `coulomb(...)`, `photon_energy(...)`, `pendulum(...)`; `/formulas` lists them all. Add `to L` (or any unit) to get the answer in it |
| Chemistry | `ideal_gas`, `boyle`, `combined_gas`, `molarity`, `amount`, `dilution`, `density`, `specific_heat`; gas constant, Planck constant and the like are filled in; pH is `-log10(0.001)` |
| Geometry | `circle_area(r = 3 m)`, `pythagoras(a = 3, b = 4)`, `heron(...)`, volumes of spheres, cylinders, cones and boxes |
| Statistics | `mean`, `median`, `mode`, `var`, `varp`, `stdev`, `stdevp`, `sum`, `range` |
| Units | `5 km to m`, `100 degC to degF`, `convert(60 mph, kph)`, `dim(5 km / 2 h)`; `/units` lists them |

## The interface

* The prompt always shows the mode, and anything unusual: `calc [scientific, auto off, rad, 4 dp]>`. Angle appears from Scientific mode up, Auto only when off, precision only when changed. `/settings` shows everything.
* Arithmetic is compact (`= expression   note`, then `Answer`); Solver results use numbered steps, a rule, an `ANSWER` heading, and a `Verification` block. The mathematics is warm light, descriptions are steel, errors rust red, and the orange accent marks the prompt, mode and answer heading.
* Output is plain text in normal scrollback: select and copy freely. It adapts to the window width on every result (descriptions wrap; expressions and matrices are never broken), degrades to 256/16/no color and to ASCII when the terminal needs it (`--ascii`, `--no-color`, `NO_COLOR`), and works piped.
* `Tab` completes commands, their arguments, and function, command and formula names. `Up`/`Down` walk the history; the grey hint completes with `Right`. A mistyped command suggests the nearest one, and a syntax error shows the position and examples for the current mode.
* `/help` is an overview; `/help <topic>` covers `modes`, `simple`, `scientific`, `solver`, `units`, `auto`, `settings`, `history` and `limits`.

## Quick start

```text
calc-nexus "17 mod 5"          one answer, then exit (a leading minus works: calc-nexus "-5^2")
calc-nexus                      interactive prompt
calc [solver, deg]> /examples   problems to copy, for maths, physics and chemistry
calc [solver, deg]> 2 + 3 * 4
calc [solver, deg]> ans * 2     ans is the previous answer
calc [solver, deg]> let m = 5 kg   remember a value; use m in later lines
```

Input conveniences: `sin 30` and `√16` without brackets, `x²`, `d/dx x^3`, `derivative of ...`, `integral of ... dx`, `ans`, `mod` / `%` for remainders, `0xFF` `0b101` `0o17` and `1_000` numbers, `**` for powers, and request words in front such as `solve x + 1 = 3` or `what is 2+2?`. Commas are not thousands separators (`1,000` is an error that says so); write `1000` or `1_000`.

## Install and run

Requires a recent stable Rust toolchain (edition 2024; developed with 1.98).

```bash
cargo run --release                      # interactive session
cargo run --release -- "(1 + 2) * 3 / 4" # one calculation, then exit
cargo run --release -- -m solver "x^2 - 5x + 6 = 0"
```

A leading minus is fine (`calc-nexus "-5^2"`). Command-line flags: `--mode`, `--auto on|off`, `--precision`, `--no-color`, `--ascii`, `--config <path>`.

## Commands

| Command | Action |
|---|---|
| `/mode [simple\|scientific\|solver]` | Show or set the mode |
| `/auto [on\|off]` | Show or set Auto |
| `/precision [0-50]` | Decimal places for approximations |
| `/angle [degrees\|radians]` | Angle unit for trigonometry (calculus always uses radians) |
| `/format [standard\|scientific]` | Write approximations normally or in e-notation |
| `/steps [on\|off]` | Show or hide the line-by-line working |
| `/color [auto\|on\|off]` | Color output (`NO_COLOR` is respected) |
| `/settings` | Show all settings |
| `/history [n\|clear]` | List calculations; re-run entry `n` |
| `/examples [topic]` | Problems to copy, by topic (basics, functions, algebra, calculus, matrices, units, physics, chemistry, stats, geometry) |
| `let name = value` | Remember a value (`let m = 5 kg`); `/vars` lists, `/vars clear` forgets |
| `/vars` | List stored names and matrices |
| `/units`, `/formulas` | List supported units and formulas, including your own |
| `/unit furlong = 201.168 m` | Define a unit in terms of existing ones (saved); `/unit remove furlong` |
| `/help [topic]` | Help overview or a topic |
| `/clear`, `/exit` | Clear the screen, quit (`Ctrl-D` also quits) |

Settings are saved to `config.toml` in the platform config directory (override with `--config` or `CALC_NEXUS_CONFIG`). Calculation history is saved to `history.txt` beside it (inputs only).

## Custom units and formulas

Add your own in `definitions.toml`, beside the config file (`/unit` writes the same file):

```toml
[[unit]]
names = ["furlong", "furlongs"]
value = "201.168 m"          # measured in units that already exist

[[formula]]
id = "spring"
title = "Hooke's law"
equation = "F = k*x"
vars = [
  { symbol = "F", name = "force", unit = "N" },
  { symbol = "k", name = "spring constant", unit = "N/m" },
  { symbol = "x", name = "extension", unit = "m" },
]
# Only needed when a variable cannot be rearranged automatically (powers, quotients):
# [formula.solve]
# r = "sqrt(G*m1*m2/F)"
```

Then `3 furlongs to m` and `spring(k = 200 N/m, x = 0.05 m)` work like the built-in ones, including unit checks and the substitution check. Units in `vars` are written like `m/s^2` or `kg*m/s^2` (no parentheses). Rearrangements are derived automatically only when the equation is a polynomial that is linear in the variable. Problems in the file are reported as warnings at startup and the rest still loads. Saving with `/unit` rewrites the file, so comments in it are not kept.

## Limitations

Calc-Nexus covers a defined subset of each area and says so when input is outside it.

- Approximate values use 64-bit floating point (about 15 significant digits), whatever the precision setting. Complex numbers are exact `a + bi` while every operation allows it (including square roots that come out whole, such as `sqrt(3+4i) = 2+i`); roots, logarithms, exponentials and trigonometry of complex values are floating point and labelled. They work in plain expressions only: complex unknowns, equations, matrices and commands with `i` are not supported, and a quadratic with no real roots reports its complex roots as text (`x = -1 ± 2i`). With Auto on, a calculation with no real value such as `sqrt(-4)` is retried with complex numbers and says so.
- Algebra works with rational coefficients. Equations have one unknown (several equations are solved as a linear system). Factoring finds common factors and rational roots, so a quartic such as `x^4 + 4` is reported as not fully factored. Inequalities have one unknown and a single comparison (`1 < x < 5` is written as two inequalities); polynomial ones are exact, others (`1/x > 2`, `sin(x) > 0.5`) are scanned numerically over [−50, 50] and labelled as approximations.
- Matrices have exact rational entries (no symbolic entries) and no decompositions. Eigenvalues are limited to 8 × 8 matrices: they are exact when rational or quadratic surds and numerical otherwise; eigenvectors are given for rational eigenvalues only, and complex eigenvalues are reported as complex but not computed.
- Integration uses a fixed set of rules (power rule, linear substitution, exp, sin, cos, tan, ln, by parts for polynomial × exp/sin/cos and `x^n ln x`); other definite integrals fall back to a clearly labelled numerical method, and improper integrals (a singularity inside the interval) are detected and reported as an error rather than evaluated. Limits use substitution, L'Hôpital's rule and degree comparison, then numerical sampling (labelled as such).
- Square roots are simplified to `k√m` and like surds are combined (`√8 + √2` gives `3√2`), but unlike surds (`√3 + √2`) are not combined, denominators are not rationalised (`1/√2`), and only square roots are simplified (not cube roots). Rational expressions are cancelled only for polynomials in one variable.
- On a narrow terminal a wide matrix is shown in blocks of columns (`Columns 1-4`, `Columns 5-8`) and a long input is broken after the commas of its arguments. Other very long expressions in the working are not broken and can scroll sideways.
- Input is limited to 4000 symbols and 100 levels of nesting; exact powers and factorials above a fixed bound are refused rather than computed.
- Built-in units and formulas come from fixed tables, extended by your own definitions (below). `degC`/`degF` support direct conversion only, and a custom unit cannot be a temperature scale.
- Physics and geometry use a fixed formula table; statistics are descriptive only.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets
cargo test
```

Beginner [guide](docs/GUIDE.md). Design notes: [architecture](docs/ARCHITECTURE.md) and [dependency research](docs/RESEARCH.md).

## License

[MIT](LICENSE)
