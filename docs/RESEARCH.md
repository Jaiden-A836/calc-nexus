# Dependency research

Versions, licenses and minimum Rust versions below were read from crates.io
metadata (`cargo info`) on 2026-10-31. Behavior claims about libraries that
are not adopted (for example "returns only values") are based on their
documented APIs and were not exercised in this project.

## Key finding: engines return answers, not working

Calc-Nexus must show the operations it actually performed. Mature expression
evaluators (`meval`, `fasteval`, `exmex`) compile an expression and return a
value; they expose no intermediate operations. Wrapping one and reconstructing
steps from its answer would fabricate working, which the project forbids.

Decision: own the small parts that define the product (tokenizer, parser,
step-recording reducer), and reuse mature crates for everything else
(big rationals, terminal input, config, CLI).

## Selected

| Area | Choice | Why |
|---|---|---|
| Exact numbers | `num-rational` 0.4 + `num-bigint` 0.4 (MIT/Apache-2.0) | Arbitrary-precision exact fractions; `0.1 + 0.2` is exactly `0.3`. `num-bigint` is pinned to 0.4 to match the version `num-rational` 0.4 uses. |
| Terminal input | `rustyline` 19 (MIT) | Line editing, persistent history, completion, hints and prompt highlighting inside native scrollback. Fits the hybrid-CLI requirement. |
| CLI args | `clap` 4 (MIT/Apache-2.0) | Standard, good errors. Enables one-shot `calc-nexus "1+1"`. |
| Config | `serde` + `toml` + `directories` | Standard config file in the platform config directory. |
| Errors | `thiserror` 2 | Typed errors without boilerplate. |
| Colors | none (about 60 lines in `theme.rs`) | Needs only 4 color depths and 6 fixed palette entries; an extra crate adds no value. |

## Evaluated and rejected (for now)

| Crate | Reason |
|---|---|
| `evalexpr` 13 | License is AGPL-3.0, incompatible with this MIT project. Value-only. |
| `meval`, `fasteval`, `exmex` | Value-only evaluators (see key finding). |
| `reedline` 0.52 | Capable, but heavier and aimed at shell-like fullscreen-ish menus; `rustyline` is lighter for a prompt. |
| `inquire` 0.9 | Reasonable for temporary selectors. Not needed yet: `/mode` plus tab completion covers selection. Revisit if a selector is wanted. |
| `symbolica` 3 | crates.io lists no standard license; it is distributed under its own terms (not verified here). Not assumed compatible with MIT. |
| `cas-rs` 0.2, `mathcore` 0.3 | Early-stage CAS crates. Would not expose trustworthy steps. Re-evaluate before Solver work. |

## Outcome for Solver mode

No new mathematics crate was added. The engines are small, purpose-built
modules over `num-rational`/`num-bigint`/`num-integer` because they must expose
their intermediate operations (see the key finding above):

* a rational polynomial type and a rule-by-rule rewriter instead of a general CAS;
* exact Gauss-Jordan over `BigRational` instead of `nalgebra` (which stays a candidate for future numeric-only work such as eigenvalues);
* a runtime unit table with exact factors instead of `uom`;
* rule-based differentiation and integration, with Simpson's rule and safeguarded Newton iteration for numerical work.

## Original plan for Solver mode

| Discipline | Plan |
|---|---|
| Algebra: simplify, expand, factor | Custom polynomial representation over `BigRational`, recording each rewrite. No mature Rust CAS exposes steps. |
| Equations and systems | Linear and quadratic solved by recorded exact algorithms; substitute solutions back for verification. |
| Matrices and row operations | Custom exact Gauss-Jordan over `BigRational` so every row operation is recorded. `nalgebra` 0.35 (Apache-2.0, Rust 1.89) is the candidate for numeric-only work (eigenvalues, SVD) where steps are not shown. |
| Calculus | Rule-based symbolic differentiation over the same expression tree, recording each rule. Integration is limited to table and linearity rules; unsupported inputs report so. |
| Units and dimensions | Runtime dimension vectors (7 SI exponents) and a unit table. `uom` 0.38 checks dimensions at compile time, which does not fit user-typed units. |
| Scientific functions | `f64` evaluation for transcendental functions, labeled as approximations; exact results kept where possible (for example `sqrt(4)`). Arbitrary precision (`rug`/`malachite`) only if needed. |
| Statistics, geometry, physics | Formula library with stated givens and substitutions; no external engine required. |
