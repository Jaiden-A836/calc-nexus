# Architecture

Single crate (`calc_nexus` library plus `calc-nexus` binary). Modules use the
modern `name.rs` plus `name/` layout; no `mod.rs`.

## Pipeline

```text
input ─▶ lexer ─▶ parser ─▶ Expr ─▶ mode gate ─▶ engine ─▶ Solution ─▶ render
                                                   │          ▲
                                                   ├─ Steps ──┤
                                                   └─ verify ─┘
```

`engine::solve_full` classifies the parsed expression:

| Input | Engine |
|---|---|
| plain numbers, units, scientific functions | `engine/arithmetic` (recorded single-operation steps) |
| `lhs = rhs`, proportions | `engine/equation` |
| several equations | `engine/matrix` (`solve_system`) |
| `simplify`, `expand`, `factor` | `engine/rewrite`, `engine/algebra` |
| vectors, matrices, stored values | `engine/matrix` |
| `diff`, `integrate`, `limit` | `engine/calculus` (+ `engine/numeric`) |
| `mean`, `var`, ... | `engine/stats` |
| formula names (`newton2`, `circle_area`, ...), `dim` | `engine/formulas` |
| an expression with unknowns (Auto) | treated as `simplify` |

## Modules

| Module | Responsibility |
|---|---|
| `main`, `cli` | Arguments, settings overrides, one-shot vs interactive |
| `session` | One line of input: command or calculation; settings, history, `ans` and `let` names; spoken and textbook forms (`d/dx`, `solve ...`, `what is ...`) are rewritten to calls here |
| `examples` | The `/examples` topics. Every line is run by `tests/examples.rs`, so the examples cannot drift |
| `command`, `repl` | Slash commands; `rustyline` loop with history and completion |
| `config` | `Settings` (mode, auto, precision, angle, format, steps, color, unicode) in TOML |
| `auto` | The Auto contract and mode suggestions |
| `lexer`, `parser`, `expr` | Text to syntax tree (equations, ratios, vectors, matrices, unit quantities) |
| `value`, `units` | Exact/approximate scalars with units; unit table, exact conversion, dimensions |
| `solution` | `Solution`, `Step`, `Op`, `Item`, `Answer`, `Verification` |
| `verify` | Independent checks for arithmetic, plus a separate `f64` evaluator |
| `number`, `render`, `theme`, `terminal` | Number formatting, working layout, colors, capability detection |
| `engine/*` | The engines above; `poly` is a rational polynomial type used as an independent normal form |

## Modes

`Simple < Scientific < Solver`; each includes the previous. `mode::required_mode`
maps every function, constant, command and formula to its lowest mode, and
the engine rejects higher-mode features with `requires <Mode> mode` (Auto
suggests the switch). Ratios and proportions are available in Simple.

Adding a discipline means: add its names to `mode`, add a module under
`engine/` that produces `Step`s, and dispatch to it from `engine::solve_full`
or `engine/commands`. Parsing, rendering, settings and history are unchanged.

## Working steps

Two layouts share one data model (`Step { item, op }`):

* **Compact** (arithmetic): `= expression   note` rows. The reducer rewrites
  the tree one operation at a time, leftmost and innermost first; tree shape
  encodes precedence. Each rewrite records an `Op` holding the exact operands
  and result, and the note is generated from that record.
* **Steps** (Solver): `Step n` blocks with the note above the expression,
  `Problem` first and the answer set apart by a rule. Notes come from the
  rule that was applied: the rewriter reports which algebraic rule it used,
  the equation solver which balancing operation, the matrix engine which row
  operation (with the full intermediate matrix), the calculus engine which
  differentiation or integration rule.

There is no step limit. Safety limits exist only to stop runaway rewriting
(10,000 rewrites per expression) and absurd sizes (exponents, matrix
dimensions), and they produce errors rather than truncated working.

Irrational values stay symbolic: `sqrt(144) + 2 * pi` reduces to `12 + 2π`
exactly, and only then does a labelled step per irrational atom switch to
floating point. The answer shows both the exact form and the approximation.

## Verification

`Verification` has four states: `Verified` (exact, independent), `ApproximatelyChecked`
(agreement within tolerance), `Unverified` (no independent check exists) and
`Failed`. A result is only `Verified` when every check was exact.

| Engine | Independent check |
|---|---|
| Arithmetic | Each operation re-checked with its inverse in exact arithmetic (powers by repeated multiplication, roots by raising back, factorials by a descending product); whole input re-evaluated by a separate `f64` evaluator; unit dimensions checked per operation. Transcendental values are compared with a second `f64` implementation, so they are `ApproximatelyChecked`. |
| Simplify / expand | Both forms converted to polynomials and compared exactly; otherwise sampled at points (`ApproximatelyChecked`). |
| Factor | Factors multiplied back and compared with the original polynomial. |
| Equations | Solutions substituted into the original equation: exactly for rational roots and for roots of the form `p + q√m` (arithmetic in ℚ(√m)); numerically for numerical roots. |
| Systems | Solution (or the parametric family) substituted into every original equation. |
| Matrices | `A·A⁻¹ = I`; determinant against cofactor expansion; products against `(BᵀAᵀ)ᵀ`; row-reduction by echelon structure, row-space containment and rank; `A·x = b`. |
| Vectors | Perpendicularity of the cross product, anticommutativity, re-summed dot products, `atan2` for angles. |
| Calculus | Derivatives against polynomial derivatives or central differences; integrals by differentiating the result; definite integrals against Simpson's rule; limits by sampling both sides. |
| Formulas | Dimension of the result; every value, including the answer, substituted into the original equation. The rearrangements themselves are tested against consistent sample values. |
| Statistics | Different formulas or properties (deviations sum to zero, shortcut variance formula, recounting). |

## Auto

A closed, deterministic set of behaviors (see `auto.rs`):

1. Shorthand syntax: `20% of 50`, implicit multiplication `2x`, `2(3 + 4)`, and `to`/`in` for conversions.
2. Relative percent: `200 + 10%` is `200 + (10% of 200)`, shown as its own labelled step.
3. Expressions with unknowns in Solver mode are simplified.
4. Mode suggestions after a failure that a mode change would fix.

Auto OFF never changes arithmetic: `%` always means `/100`, shorthand is a
syntax error (with a hint when Auto would have understood it), and no
suggestions are made. All Solver commands and `convert(...)` work with Auto off.

## Interface

Hybrid CLI: banner, then a prompt in native scrollback. No fullscreen UI.
`calc-nexus "<expr>"` runs once and exits (non-zero on error).

* **Prompt** (`Session::prompt`): `calc [mode, extras]> `; `repl` colors it (name and arrow orange, mode brackets steel).
* **Layout** (`render`): two layouts over the same data. *Compact* rows are `= expression   note`; *Steps* blocks are `Step n` notes above expressions, then a rule, an `ANSWER` heading, and `Verification` with optional worked substitution lines (`Solution::evidence`). The renderer is told the available width (`terminal::width`, re-read for every result, so resizing works) and wraps prose only; mathematics is never broken.
* **Theme** (`theme`): roles map to the Industrial Forge palette — Accent (burnt orange), Answer/Expression (warm light, answer bold), Muted (steel), Error (rust red), Rule (slate). Backgrounds are left to the user's terminal. Color depth falls back truecolor → 256 → 16 → none, and Unicode symbols fall back to ASCII.
* **Help** (`Renderer::help`): an overview plus topic pages. A test runs every example the help advertises, so the help cannot drift from the implementation.

## Keeping `/ref` up to date

`/ref` is the built-in reference (symbols, constants, functions, formulas, units). **It must change
whenever the calculator's vocabulary changes.** Add or change any of the following and `/ref` has
to follow in the same commit:

| You add | Where `/ref` learns about it |
|---|---|
| A symbol, operator or Greek letter people may type | a card in `src/reference.rs` (`TOPICS`, topic `symbols` or `greek`) |
| A built-in function or solver command (`mode.rs` lists) | a card in `src/reference.rs` (any topic: `functions`, `more`, `algebra`, `matrices`, `stats`, `numbers`) |
| A constant, helper function or alias | a row in `src/shortcuts.rs` (`CONSTANTS`, `HELPERS`, `ALIASES`); `/ref` builds its pages from these tables, so nothing else is needed |
| A formula | `src/engine/formulas.rs`; `/ref <id>` is built from the formula table |
| A unit | `src/units.rs`; `/ref <name>` is built from the unit table |

Every card carries a line to copy (`try`). Tests enforce this:

* `every_reference_line_runs_and_every_name_is_found` runs each card's example and looks every name up.
* `every_known_name_has_a_reference_page` fails, naming the missing entries, when a function, command, constant or formula has no page.

Typing savers live in `src/shortcuts.rs` and `src/engine/numtheory.rs`. Constants and helpers are
written out as ordinary input before the line is worked out, so the working shows what was
calculated and the usual verification applies; the whole-number helpers (`isprime`, `factors`,
`divisors`, `nextprime`, `totient`, `fib`, `digsum`) are engines that verify with a second method.


## Naming rules

Names the user types are named like functions in code. Someone who has never seen the project should know what a name does from reading it.

- `snake_case`: lowercase letters, digits and single underscores. No spaces, hyphens or capitals.
- Spell it out and say what it does: `celsius_to_fahrenheit`, `percent_change`, `is_prime`. Not `c_to_f`, `pctchange`, `isprime`.
- Conversions are `x_to_y`, yes/no questions start with `is_`, and a name that gives a number says what number (`tip_amount`, `digit_sum`).
- Parameters are named too: `hypotenuse(a, b)`, `clamp(value, low, high)`. Only `a`, `b` and `n` may be one letter.
- Do not reuse a formula name (`compound_interest(P=…)`) for a helper that takes positional values.
- A short or older name stays as an alias so existing input keeps working. The long name is the one `/ref`, completion and the examples show.
- A test in `src/shortcuts.rs` enforces the case, length and parameter rules.

## Completion

Tab completion ranks matches the way an editor does (`src/complete.rs`): names that start with the letters, then names whose words start with them (`ctf` finds `celsius_to_fahrenheit`), then names that contain them, then letters in order. Each match shows its call shape and meaning, choosing a function adds `(`, and typing `name(` shows its parameters dimmed. A new name added to `src/shortcuts.rs` is completed with no other change.
