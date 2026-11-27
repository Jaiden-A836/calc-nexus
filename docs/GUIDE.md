# Calc-Nexus guide

A first-time walkthrough. No syntax to learn beforehand: type the problem the way you would
write it on paper, press Enter, and read the working.

## 1. Start it

```bash
calc-nexus                  # the interactive calculator
calc-nexus "3x + 5 = 20"    # one problem, then exit
```

If you are running from the source folder, use `cargo run --release --` in place of
`calc-nexus`.

You will see a prompt:

```text
calc [solver, deg]>
```

Type a problem and press Enter. `Ctrl-Q`, `Ctrl-D` or `/exit` leaves. `Up` and `Down` bring back earlier
lines, and `Tab` completes names.

## 2. Try five things

| Type this | What you get |
|---|---|
| `2 + 3 * 4` | `14`, with every step shown |
| `3x + 5 = 20` | `x = 5`, with the balancing steps and a check |
| `sin 30` | `1/2` (angles are in degrees) |
| `5 km to m` | `5000 m` |
| `ideal_gas(n = 1 mol, T = 273.15 K, P = 1 atm) to L` | `22.4 L` |

Everything you type is checked a second way. The line under the answer says whether the check
agreed: `verified`, `approximately checked`, `not independently verified`, or `CHECK FAILED`.

## 3. Find what to type

Inside the calculator:

| Command | Shows |
|---|---|
| `/examples` | the topics: basics, functions, algebra, calculus, matrices, units, physics, chemistry, stats, geometry |
| `/examples chemistry` | lines you can copy, each with a one-line explanation |
| `/help` | every command |
| `/ref` | the reference: what symbols, constants, functions and units mean and how to type them. `/ref pi`, `/ref √`, `/ref hypot`, `/ref ideal_gas`, `/ref kg`; `/ref` alone lists the pages |
| `/formulas` | every physics, chemistry and geometry formula |
| `/units` | every unit |

Every line in `/examples` is run by the test suite, so each one works as written.

## 4. Writing problems

You do not need special syntax.

- **Arithmetic:** `+ - * / ^`, brackets, `%`, `17 mod 5`, `5!`, `2**10`. Write big numbers as
  `1000000` or `1_000_000`. A comma is not a thousands separator, and `1,000` says so.
- **Functions:** brackets are optional for one number: `sqrt 144`, `sin 30`, `√16`, `x²`.
- **Equations:** write them with `=`. `x^2 - 5x + 6 = 0`, or two at once: `x + y = 10; x - y = 2`.
- **Inequalities:** `2x + 3 < 7`.
- **Calculus:** `diff(x^3, x)`, `d/dx sin(x)`, `derivative of x^3`, `integrate(x^2, x)`,
  `integral of x^2 dx`, `limit(sin(x)/x, x, 0)`.
- **Angles:** the default angle is degrees, so `sin(30)` is `1/2`. A `pi` inside `sin`, `cos` or
  `tan` means 180 degrees, so `sin(pi/6)` is also `1/2` (the answer says so). `30 deg` is 30
  degrees. Calculus always uses radians.
- **Other trigonometry:** `sec`, `csc`, `cot`, `asin`, `acos`, `atan`, `sinh`, `cosh`, `tanh`.
- **Rearrange a formula:** `solve v = u + a*t for t` gives `t = (-u + v) / a`. This works for
  equations of degree 1 or 2 in that letter, including `solve a x^2 + b x + c = 0 for x`.
- **Systems with a curve:** `solve y = x^2; y = x + 2` and `solve x^2 + y^2 = 25; x = 3` work when
  one equation is linear in an unknown. Each solution is checked in both equations.
- **Number bases and bits:** `255 to hex`, `0xFF to bin`, `1010 bin to dec`, `255 to base 7`,
  `bin(10)` and `oct(64)` show the division working. Bit operations: `12 and 10`, `12 xor 10`,
  `12 | 3`, `1 << 4`, `256 >> 2`, `not(5)`, and `twos(-5, 8)` for 8-bit two's complement.
- **Chemistry:** `molar mass of Ca(OH)2` (or `molar_mass(C6H12O6)`) shows the atom counts, the
  working and the mass percent of each element. `pH(1e-3)` gives 3 and `pOH(x)` works the same way.
- **Formulas without spaces:** `solve PV = nRT for T` and `solve s = F/A for A` work, as do
  formulas where the letter sits inside a root, power or logarithm (`solve T = 2*pi*sqrt(L/g) for L`).
- **Words in front are fine:** `solve x + 1 = 3`, `what is 2+2?`, `factor x^2 - 9`.
- **The previous answer:** `ans`. For example `ans * 2`.
- **Hex and binary:** `0xFF`, `0b101`, `0o17`.

### Ambiguous division

`6/2(1+2)` can mean `(6/2)(1+2) = 9` or `6/(2(1+2)) = 1`. Calc-Nexus does not guess. It asks
you to add brackets and shows both forms.

### Calculus in more detail

| Type | Examples |
|---|---|
| Derivatives | `diff(x^3 sin(x), x)`, `diff(e^(2x) cos(x), x)`, `diff(x^3, x, 2)` (second derivative) |
| Integrals | `integrate(x e^x, x)`, `integrate(sin(x) cos(x), x)`, `integrate(1/(x^2+2x+5), x)`, `integrate(x^3/(x^2+1), x)`, `integrate(sin(x)^3, x)` |
| Definite | `integrate(x^2, x, 0, 3)` gives `9`; `integrate(sin(x)^3, x, 0, pi)` gives `4/3` |
| Improper | `integrate(e^(-x), x, 0, oo)` gives `1`; `integrate(1/x, x, 1, oo)` says it diverges |
| Limits | `limit(sin(x)/x, x, 0)`, `limit(1/x, x, 0, right)`, `limit((x^2+3x)/(2x^2-1), x, oo)` |
| Series | `taylor(e^x, x, 0, 4)` or `maclaurin(cos(x), 4)`; `sum(1/k^2, k, 1, 10)`, `prod(k, k, 1, 5)` |

When no antiderivative is found, a definite integral falls back to a numerical method and says so.

## 4b. Typing less

- **Spoken forms:** `x^2 - 5x + 6 factor`, `solve x^2-5x+6` (no `=` means `= 0`), `solve for x: 2x+1=5`,
  `limit sin(x)/x as x->0`, `mean of 1,2,3`, `hex 255`, `is 97 prime`, `prime factors of 360`.
- **Formulas without names:** `circle_area(3)`, `slope(0, 0, 2, 4)`, `kinetic_energy(2 kg, 3 m/s)`.
  Values fill the variables in the order `/ref <formula>` shows (skipping the result and any with a
  default); `name = value` still works.
- **Helpers:** `hypotenuse(3, 4)`, `percent_of(5, 20)`, `percent_change(80, 100)`, `discount(80, 25)`, `tip_amount(48, 18)`,
  `celsius_to_fahrenheit(37)`, `clamp(15, 0, 10)`, `sec(60)`. `/ref helpers` lists them all.
- **Constants:** `tau`, `phi`, `speed_of_light`, `gravity`, `planck`, `boltzmann`, `avogadro`,
  `gas_constant`, `elementary_charge`, `earth_mass` and more, each with its units. `/ref physical` lists them.
- **Whole numbers:** `is_prime(97)`, `factors(360)`, `divisors(36)`, `next_prime(100)`, `euler_totient(36)`, `fibonacci(30)`, `digit_sum(12345)`.
- **Tab** completes names (twice lists every match), the grey text shows the shape of a call, and Right arrow accepts it.

## 5. Units

Put the unit after the number: `60 mph to m/s`, `5 km + 300 m`, `10 N / 5 kg`. Units are
checked, so `5 kg + 3 m` is an error that says why. SI prefixes work on common units (`100 uF`,
`5 nC`, `3 GPa`), `in` means inches after a number (`5 ft + 3 in`), and a unit with a divisor can
use brackets (`4186 J/(kg*K)`). Temperatures use `degC` and `degF`: `25 degC to K`. `/units` lists them. Add your own with
`/unit furlong = 201.168 m`.

## 6. Physics and chemistry formulas

A formula is solved for whichever value you leave out.

```text
newton2(m = 5 kg, a = 2 m/s^2)       finds F
newton2(m = 5 kg, F = 10 N)          finds a
ideal_gas(n = 1 mol, T = 273.15 K, P = 1 atm) to L
```

- Give units on every value. A bare number is assumed to be in the formula's own unit, and the
  working says so.
- Constants such as `g`, `R`, `h`, `c` and `k` are filled in. You can override one by giving it.
- Add `to <unit>` after the formula to get the answer in that unit.
- `/formulas` lists them. `/help units` explains units. Add your own formulas in
  `definitions.toml` (see the README).

Available now:

| Area | Formulas |
|---|---|
| Motion | `velocity`, `displacement`, `velocity_squared`, `speed`, `freefall_velocity`, `freefall_height`, `pendulum` |
| Forces | `newton2`, `weight`, `friction`, `hooke`, `centripetal`, `gravitation`, `escape_velocity`, `pressure`, `buoyancy`, `torque` |
| Energy | `work`, `kinetic_energy`, `potential_energy`, `power`, `power_force`, `mass_energy`, `specific_heat` |
| Momentum | `momentum`, `impulse` |
| Electricity | `ohm`, `electric_power`, `charge`, `resistors_series`, `resistors_parallel`, `coulomb`, `capacitor_energy`, `capacitance` |
| Waves and light | `wave_speed`, `photon_energy`, `photon_wavelength`, `thin_lens`, `de_broglie` |
| Chemistry | `ideal_gas`, `boyle`, `charles`, `gay_lussac`, `combined_gas`, `molarity`, `amount`, `dilution`, `density`, `latent_heat` |
| Geometry | `circle_area`, `circumference`, `rectangle_area`, `rectangle_perimeter`, `triangle_area`, `heron`, `pythagoras`, `trapezoid_area`, `sphere_volume`, `sphere_area`, `cylinder_volume`, `cylinder_area`, `cone_volume`, `box_volume`, `distance`, `slope`, `arc_length`, `sector_area` |
| Algebra | `compound_interest`, `arithmetic_sum` |

pH is a one-liner: `-log10(0.001)` is `3`.

## 7. Remember values

```text
let m = 5 kg
let a = 2 m/s^2
m * a               10 N
/vars               lists what you stored
/vars clear         forgets everything
```

A name straight after a number stays a unit, so with `let m = 5 kg`, the text `5 m` is still
five metres. Matrices are stored the same way: `A = [[1, 2], [3, 4]]`, then `A^2`, `inv(A)`,
`A^-1`.

## 8. Modes

The default mode is Solver, which allows everything. The modes exist if you prefer a smaller
calculator: `/mode simple` (arithmetic, fractions, percentages, ratios, `mod`, `gcd`, `round`),
`/mode scientific` (adds roots, trigonometry, logs, constants, complex numbers), `/mode solver`
(adds equations, algebra, calculus, matrices, units, formulas, statistics). Using something from a
higher mode tells you which mode it needs.

## 9. Settings

| Command | Effect |
|---|---|
| `/angle rad` | trigonometry in radians (calculus always uses radians) |
| `/precision 4` | 4 decimal places for approximations |
| `/format sci` | write approximations as `1.5e3` |
| `/steps off` | answer and check only |
| `/auto off` | turn off the shorthand such as `20% of 50` and `2x` |
| `/settings` | show everything |

Settings are saved. Command-line flags such as `--precision 4` or `--mode simple` apply to one
run only.

## 10. When something goes wrong

| You see | It means |
|---|---|
| `unknown function 'sinn'; did you mean 'sin'?` | a typo in a name. The suggestion is the nearest match. |
| `requires Scientific mode` | switch with the `/mode` command it prints. |
| `ambiguous: a division followed by a product` | add brackets, as above. |
| `m (mass) must be a mass (like kg), but 5 s is a time` | the unit does not fit that variable. |
| `give a value for every variable except the one to find` | leave out exactly one value. |
| `CHECK FAILED` | the independent check disagreed. Please report the input. |
| `approximation` | the exact answer is not a simple number, so a 64-bit decimal is shown. |

Syntax errors point at the problem with a caret and print examples for the current mode.

## 11. What it cannot do

See *Limitations* in the README. In short: one unknown per equation (several equations are solved
as a linear system), symbolic integration covers the common rules, matrices have exact rational
entries only, and approximations use 64-bit floating point.
