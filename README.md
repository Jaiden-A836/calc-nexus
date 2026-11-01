# Calc-Nexus

A lightweight, Rust-powered terminal calculator built for far more than basic
arithmetic. It shows clear, line-by-line working with every answer and checks
its results independently.

> **Status: foundation.** Simple mode arithmetic works end to end. Scientific
> and Solver modes are selectable, but their functions are not implemented yet
> and report that clearly instead of guessing.

## Features

- Exact arithmetic with big rationals: `0.1 + 0.2` is exactly `0.3`, `1/3` stays `1/3`.
- Vertical working, one operation per line, then a distinct answer.
- Independent verification of each result (inverse operations plus a floating-point cross-check).
- Hybrid CLI: continuous prompt in normal terminal scrollback, with history and tab completion.
- `Auto` setting for natural shorthand (`20% of 50`, `200 + 10%`, `2(3 + 4)`).
- Industrial Forge theme with fallbacks for limited color and Unicode terminals.

## Modes

| Mode | Purpose | Status |
|---|---|---|
| Simple | Arithmetic, fractions, percentages, powers | Works (integer exponents) |
| Scientific | Roots, trigonometry, logarithms, constants | Planned |
| Solver | Algebra, matrices, calculus, physics, units | Planned |

## Install and run

Requires a recent stable Rust toolchain (edition 2024; developed with 1.98).

```bash
cargo run --release
cargo run --release -- "(1 + 2) * 3 / 4"
```

## Example

```text
calc> 200 + 10%
  200 + 10%
= 200 + 20    Auto: 10% of 200 = 20
= 220         200 + 20 = 220

Answer  220
Check   ✓ verified (2 operations re-checked by inverse; floating-point cross-check agrees)
```

## Commands

| Command | Action |
|---|---|
| `/mode [simple\|scientific\|solver]` | Show or set the mode |
| `/auto [on\|off]` | Show or set Auto |
| `/precision [0-50]` | Show or set decimal places for approximations |
| `/settings` | Show current settings |
| `/help` | Show help |
| `/quit` | Exit |

Command-line flags: `--mode`, `--auto on|off`, `--precision`, `--no-color`,
`--ascii`, `--config <path>`.

## Configuration

Settings are saved to `config.toml` in the platform config directory
(override with `--config` or `CALC_NEXUS_CONFIG`).

```toml
mode = "simple"
auto = true
precision = 10
color = "auto"   # auto | always | never
unicode = "auto" # auto | always | never
```

`NO_COLOR` is respected.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets
cargo test
```

Design notes: [architecture](docs/ARCHITECTURE.md) and [dependency research](docs/RESEARCH.md).

## License

[MIT](LICENSE)
