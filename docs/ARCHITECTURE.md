# Architecture

Single crate (`calc_nexus` library plus `calc-nexus` binary). Modules use the
modern `name.rs` plus `name/` layout; no `mod.rs`.

## Pipeline

```text
input ─▶ lexer ─▶ parser ─▶ Expr ─▶ mode gate ─▶ reducer ─▶ Solution ─▶ render
                                                    │           ▲
                                                    └─ Steps ───┤
                                              verify (independent checks)
```

| Module | Responsibility |
|---|---|
| `main`, `cli` | Arguments, settings overrides, one-shot vs interactive. |
| `session` | Handles one line: slash command or calculation. Owns `Settings`. Persists changes. |
| `command` | Parses `/help`, `/mode`, `/auto`, `/precision`, `/settings`, `/quit`. |
| `config` | `Settings` (mode, auto, precision, color, unicode) in TOML. `CALC_NEXUS_CONFIG` overrides the path. |
| `auto` | The Auto contract (below) and mode suggestions. |
| `lexer`, `parser`, `expr` | Text to syntax tree. `Group` nodes keep the user's parentheses. |
| `mode` | `Mode` enum and `required_mode(name)` capability table. |
| `engine` | Parses, gates names by mode, runs the reducer, verifies. |
| `engine/arithmetic` | Exact rational reducer: one recorded operation per step. |
| `solution` | `Solution`, `Step`, `Op`, `Verification`. |
| `verify` | Independent result checks. |
| `number` | Exact decimal parsing and rational formatting. |
| `render`, `theme`, `terminal` | Working layout, Industrial Forge colors, color-depth and Unicode fallbacks. |
| `repl` | `rustyline` loop: history, completion, hints. |

## Modes

`Simple < Scientific < Solver`; each mode includes the previous one.
`required_mode(name)` maps every known function, constant or discipline to the
lowest mode that offers it. Using a name above the current mode fails with
`requires <Mode> mode`, and Auto suggests the switch. Names whose engine does
not exist yet fail with `not implemented` rather than guessing.

Adding a discipline (for example matrices) means: add its names to
`required_mode`, add a module under `engine/` that produces `Step`s from an
`Expr`, and dispatch to it from `engine::solve`. The parser, rendering,
settings and verification entry point are unchanged.

## Working steps

The reducer rewrites the syntax tree one operation at a time, leftmost and
innermost first; tree shape encodes precedence. Each rewrite records an `Op`
holding the exact operands and result. The display is generated from the
recorded `Op`s and rewritten expressions, never from the final answer, so
shown working is what was computed. Rendering rules: one operation per line,
`=` continuation lines, notes in a muted column, answer set apart.

New disciplines extend `Op` (for example row operations) with the data needed
to re-check them.

## Verification

`Verification` has four states: `Verified`, `ApproximatelyChecked`,
`Unverified`, `Failed`. Implemented checks for arithmetic:

1. Every recorded operation is re-checked exactly with its inverse
   (`a + b = c` checked as `c - b = a`; powers re-checked by repeated
   multiplication instead of the evaluator's exponentiation).
2. The original input is re-evaluated in `f64` and compared with a relative
   tolerance of 1e-9. A disagreement is `Failed`.

Planned per discipline: substitute solutions into original equations, verify
matrix results via properties (`A·A⁻¹ = I`), unit/dimension consistency,
exact-vs-numeric comparison. `ApproximatelyChecked` is for results only
verifiable numerically; `Unverified` for results with no independent check.
Domain errors (division by zero, `0^0`) are raised during evaluation.

## Auto

A closed, deterministic set of behaviors (see `auto.rs`):

1. Shorthand syntax: `20% of 50`, implicit multiplication `2(3 + 4)`.
2. Relative percent: `200 + 10%` is `200 + (10% of 200)`.
3. Mode suggestions after a failure that a mode change would fix.

Planned: recognizing supported unit-conversion phrases. Auto OFF never changes
arithmetic: `%` always means `/100`, shorthand is a syntax error, no
suggestions. Every Auto rewrite appears as its own labeled step.

## Interface

Hybrid CLI: banner, then a `calc>` prompt in native scrollback. No fullscreen
UI. `calc-nexus "<expr>"` runs once and exits (non-zero on error).

Colors follow the palette: orange for prompt and highlights, warm light for
expressions, steel for supporting text, rust red for errors, slate for rules.
Color depth is detected (`NO_COLOR`, `TERM`, `COLORTERM`, TTY) with truecolor,
256-color, 16-color and none; Unicode symbols (`× ÷ − ≈ ✓ ─`) fall back to
ASCII (`* / - ~= OK -`). `color` and `unicode` settings force either way.
