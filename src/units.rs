//! Units, dimensions and exact unit conversion.

use std::sync::RwLock;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, ToPrimitive, Zero};

use crate::error::EvalError;

/// Exponents of the SI base dimensions: length, mass, time, current,
/// temperature, amount of substance, luminous intensity.
pub type Dim = [i8; 7];

pub const DIMENSIONLESS: Dim = [0; 7];

const fn dim(l: i8, m: i8, t: i8, i: i8, th: i8, n: i8) -> Dim {
    [l, m, t, i, th, n, 0]
}

/// A named unit with an exact factor to its coherent SI unit.
#[derive(Debug, PartialEq, Eq)]
pub struct UnitDef {
    pub names: &'static [&'static str],
    pub dim: Dim,
    num: i128,
    den: i128,
    /// For offset scales (Celsius, Fahrenheit): kelvin = value * factor + offset.
    offset: Option<(i128, i128)>,
}

impl UnitDef {
    pub fn dimension(&self) -> Dim {
        self.dim
    }

    pub fn symbol(&self) -> &'static str {
        self.names[0]
    }

    pub fn factor(&self) -> BigRational {
        BigRational::new(self.num.into(), self.den.into())
    }

    fn offset(&self) -> BigRational {
        self.offset.map_or_else(BigRational::zero, |(n, d)| {
            BigRational::new(n.into(), d.into())
        })
    }
}

const fn u(names: &'static [&'static str], dim: Dim, num: i128, den: i128) -> UnitDef {
    UnitDef {
        names,
        dim,
        num,
        den,
        offset: None,
    }
}

const LEN: Dim = dim(1, 0, 0, 0, 0, 0);
const MASS: Dim = dim(0, 1, 0, 0, 0, 0);
const TIME: Dim = dim(0, 0, 1, 0, 0, 0);
const CUR: Dim = dim(0, 0, 0, 1, 0, 0);
const TEMP: Dim = dim(0, 0, 0, 0, 1, 0);
const MOL: Dim = dim(0, 0, 0, 0, 0, 1);
const VOL: Dim = dim(3, 0, 0, 0, 0, 0);
const SPEED: Dim = dim(1, 0, -1, 0, 0, 0);
const FORCE: Dim = dim(1, 1, -2, 0, 0, 0);
const ENERGY: Dim = dim(2, 1, -2, 0, 0, 0);
const POWER: Dim = dim(2, 1, -3, 0, 0, 0);
const PRESSURE: Dim = dim(-1, 1, -2, 0, 0, 0);
const FREQ: Dim = dim(0, 0, -1, 0, 0, 0);
const CHARGE: Dim = dim(0, 0, 1, 1, 0, 0);
const VOLT: Dim = dim(2, 1, -3, -1, 0, 0);
const OHM: Dim = dim(2, 1, -3, -2, 0, 0);
const FARAD: Dim = dim(-2, -1, 4, 2, 0, 0);

pub static UNITS: &[UnitDef] = &[
    u(&["m", "meter", "meters", "metre", "metres"], LEN, 1, 1),
    u(
        &["km", "kilometer", "kilometers", "kilometre", "kilometres"],
        LEN,
        1000,
        1,
    ),
    u(&["cm", "centimeter", "centimeters"], LEN, 1, 100),
    u(&["mm", "millimeter", "millimeters"], LEN, 1, 1000),
    u(&["um", "µm", "μm", "micrometer"], LEN, 1, 1_000_000),
    u(&["nm", "nanometer"], LEN, 1, 1_000_000_000),
    u(&["mi", "mile", "miles"], LEN, 1_609_344, 1000),
    u(&["yd", "yard", "yards"], LEN, 9144, 10_000),
    u(&["ft", "foot", "feet"], LEN, 3048, 10_000),
    u(&["inch", "inches"], LEN, 254, 10_000),
    u(&["nmi"], LEN, 1852, 1),
    u(&["kg", "kilogram", "kilograms"], MASS, 1, 1),
    u(&["g", "gram", "grams"], MASS, 1, 1000),
    u(&["mg", "milligram", "milligrams"], MASS, 1, 1_000_000),
    u(&["tonne", "tonnes"], MASS, 1000, 1),
    u(
        &["lb", "lbs", "pound", "pounds"],
        MASS,
        45_359_237,
        100_000_000,
    ),
    u(
        &["oz", "ounce", "ounces"],
        MASS,
        28_349_523_125,
        1_000_000_000_000,
    ),
    u(&["s", "sec", "second", "seconds"], TIME, 1, 1),
    u(&["ms", "millisecond", "milliseconds"], TIME, 1, 1000),
    u(&["us", "µs", "μs"], TIME, 1, 1_000_000),
    u(&["min", "minute", "minutes"], TIME, 60, 1),
    u(&["h", "hr", "hour", "hours"], TIME, 3600, 1),
    u(&["day", "days"], TIME, 86_400, 1),
    u(&["week", "weeks"], TIME, 604_800, 1),
    u(&["yr", "year", "years"], TIME, 31_557_600, 1),
    u(&["A", "amp", "amps", "ampere", "amperes"], CUR, 1, 1),
    u(&["mA"], CUR, 1, 1000),
    u(&["K", "kelvin"], TEMP, 1, 1),
    UnitDef {
        names: &["degC", "°C", "celsius"],
        dim: TEMP,
        num: 1,
        den: 1,
        offset: Some((27_315, 100)),
    },
    UnitDef {
        names: &["degF", "°F", "fahrenheit"],
        dim: TEMP,
        num: 5,
        den: 9,
        offset: Some((45_967, 180)),
    },
    u(&["mol", "mole", "moles"], MOL, 1, 1),
    u(
        &["L", "l", "liter", "liters", "litre", "litres"],
        VOL,
        1,
        1000,
    ),
    u(
        &["mL", "ml", "milliliter", "milliliters"],
        VOL,
        1,
        1_000_000,
    ),
    u(&["mph"], SPEED, 44_704, 100_000),
    u(&["kph"], SPEED, 1000, 3600),
    u(&["knot", "knots"], SPEED, 1852, 3600),
    u(&["N", "newton", "newtons"], FORCE, 1, 1),
    u(&["kN"], FORCE, 1000, 1),
    u(&["J", "joule", "joules"], ENERGY, 1, 1),
    u(&["kJ"], ENERGY, 1000, 1),
    u(&["MJ"], ENERGY, 1_000_000, 1),
    u(&["cal"], ENERGY, 4184, 1000),
    u(&["kcal"], ENERGY, 4184, 1),
    u(&["Wh"], ENERGY, 3600, 1),
    u(&["kWh"], ENERGY, 3_600_000, 1),
    u(&["eV"], ENERGY, 1_602_176_634, 10i128.pow(28)),
    u(&["W", "watt", "watts"], POWER, 1, 1),
    u(&["kW"], POWER, 1000, 1),
    u(&["MW"], POWER, 1_000_000, 1),
    u(&["Pa", "pascal"], PRESSURE, 1, 1),
    u(&["kPa"], PRESSURE, 1000, 1),
    u(&["MPa"], PRESSURE, 1_000_000, 1),
    u(&["bar"], PRESSURE, 100_000, 1),
    u(&["atm"], PRESSURE, 101_325, 1),
    u(&["Hz", "hertz"], FREQ, 1, 1),
    u(&["kHz"], FREQ, 1000, 1),
    u(&["MHz"], FREQ, 1_000_000, 1),
    u(&["C", "coulomb", "coulombs"], CHARGE, 1, 1),
    u(&["V", "volt", "volts"], VOLT, 1, 1),
    u(&["mV"], VOLT, 1, 1000),
    u(&["kV"], VOLT, 1000, 1),
    u(&["ohm", "ohms", "Ω"], OHM, 1, 1),
    u(&["kohm", "kΩ"], OHM, 1000, 1),
    u(&["F", "farad", "farads"], FARAD, 1, 1),
    // ----- more lengths, volumes, masses, pressures, forces and energies -----
    u(&["angstrom", "Å"], LEN, 1, 10_000_000_000),
    u(&["au"], LEN, 149_597_870_700, 1),
    u(&["ly"], LEN, 9_460_730_472_580_800, 1),
    u(
        &["gal", "gallon", "gallons"],
        VOL,
        3_785_411_784,
        1_000_000_000_000,
    ),
    u(
        &["qt", "quart", "quarts"],
        VOL,
        946_352_946,
        1_000_000_000_000,
    ),
    u(
        &["pt", "pint", "pints"],
        VOL,
        473_176_473,
        1_000_000_000_000,
    ),
    u(&["cup", "cups"], VOL, 2_365_882_365, 10_000_000_000_000),
    u(&["floz"], VOL, 295_735_295_625, 10_000_000_000_000_000),
    u(&["tbsp"], VOL, 1_478_676_478_125, 100_000_000_000_000_000),
    u(&["tsp"], VOL, 492_892_159_375, 100_000_000_000_000_000),
    u(&["dL", "dl"], VOL, 1, 10_000),
    u(&["uL", "µL", "μL"], VOL, 1, 1_000_000_000),
    u(&["ug", "µg", "μg"], MASS, 1, 1_000_000_000),
    u(
        &["amu", "Da"],
        MASS,
        16_605_390_666,
        10_000_000_000_000_000_000_000_000_000_000_000_000,
    ),
    u(&["mmol"], MOL, 1, 1000),
    u(&["psi"], PRESSURE, 6_894_757_293_168, 1_000_000_000),
    u(&["mmHg"], PRESSURE, 133_322_387_415, 1_000_000_000),
    u(&["torr"], PRESSURE, 101_325, 760),
    u(&["lbf"], FORCE, 44_482_216_152_605, 10_000_000_000_000),
    u(&["kgf"], FORCE, 980_665, 100_000),
    u(&["dyn"], FORCE, 1, 100_000),
    u(&["BTU", "btu"], ENERGY, 105_505_585_262, 100_000_000),
    u(&["erg"], ENERGY, 1, 10_000_000),
    u(&["MeV"], ENERGY, 1_602_176_634, 10i128.pow(22)),
    u(&["hp"], POWER, 74_569_987_158_227, 100_000_000_000),
    u(&["GHz"], FREQ, 1_000_000_000, 1),
    u(&["T", "tesla"], dim(0, 1, -2, -1, 0, 0), 1, 1),
    u(&["H", "henry"], dim(2, 1, -2, -2, 0, 0), 1, 1),
];

/// Units that name a coherent derived dimension, in preference order.
const DERIVED: [&str; 8] = ["N", "J", "W", "Pa", "V", "ohm", "C", "F"];

/// Units defined by the user (in `definitions.toml` or with `/unit`). They live for the rest of
/// the program: a value may still refer to a unit after it is removed, so definitions are
/// leaked rather than freed. The number of definitions is bounded by what the user writes.
static USER_UNITS: RwLock<Vec<&'static UnitDef>> = RwLock::new(Vec::new());

/// SI prefixes accepted in front of the symbols in `PREFIXABLE`: symbol and power of ten.
const PREFIXES: &[(&str, i32)] = &[
    ("G", 9),
    ("M", 6),
    ("k", 3),
    ("m", -3),
    ("u", -6),
    ("µ", -6),
    ("μ", -6),
    ("n", -9),
    ("p", -12),
    ("f", -15),
];

/// Base units that take an SI prefix (`uF`, `nC`, `pA`, `GPa`, ...).
const PREFIXABLE: &[&str] = &[
    "m", "g", "s", "A", "mol", "L", "N", "J", "W", "Pa", "Hz", "C", "V", "ohm", "F", "H", "T",
    "eV", "bar",
];

static PREFIXED: RwLock<Vec<&'static UnitDef>> = RwLock::new(Vec::new());

/// `prefix + base`, for example `uF` = 1e-6 F. Built once per name and kept for the program.
fn prefixed(name: &str) -> Option<&'static UnitDef> {
    if let Ok(cache) = PREFIXED.read()
        && let Some(found) = cache.iter().copied().find(|d| d.names[0] == name)
    {
        return Some(found);
    }
    let (prefix, power) = PREFIXES.iter().find(|(p, _)| name.starts_with(p))?;
    let rest = &name[prefix.len()..];
    if !PREFIXABLE.contains(&rest) {
        return None;
    }
    let base = UNITS.iter().find(|d| d.names.contains(&rest))?;
    let scale = 10i128.checked_pow(power.unsigned_abs())?;
    let (num, den) = if *power >= 0 {
        (base.num.checked_mul(scale)?, base.den)
    } else {
        (base.num, base.den.checked_mul(scale)?)
    };
    let names: &'static [&'static str] =
        Box::leak(Box::new([&*Box::leak(name.to_string().into_boxed_str())]));
    let def: &'static UnitDef = Box::leak(Box::new(UnitDef {
        names,
        dim: base.dim,
        num,
        den,
        offset: None,
    }));
    PREFIXED.write().ok()?.push(def);
    Some(def)
}

pub fn lookup(name: &str) -> Option<&'static UnitDef> {
    UNITS
        .iter()
        .find(|d| d.names.contains(&name))
        .or_else(|| {
            USER_UNITS
                .read()
                .ok()?
                .iter()
                .copied()
                .find(|d| d.names.contains(&name))
        })
        .or_else(|| prefixed(name))
}

/// Every known unit: the built-in table, then the user's definitions.
pub fn all() -> Vec<&'static UnitDef> {
    let mut out: Vec<&'static UnitDef> = UNITS.iter().collect();
    out.extend(user_units());
    out
}

/// The units the user defined.
pub fn user_units() -> Vec<&'static UnitDef> {
    USER_UNITS.read().map(|u| u.clone()).unwrap_or_default()
}

/// True when `name` is a legal new unit name: letters (and `_`, `µ`, `°`, `Ω`) only.
fn valid_unit_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 24
        && name
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '_' | '°'))
}

/// Defines a unit equal to `factor` of the coherent SI unit of dimension `dim`.
/// The first name is the symbol shown in answers.
pub fn define_unit(
    names: &[String],
    dim: Dim,
    factor: &BigRational,
    reserved: &dyn Fn(&str) -> bool,
) -> Result<&'static UnitDef, String> {
    let Some(first) = names.first() else {
        return Err("a unit needs at least one name".into());
    };
    for name in names {
        if !valid_unit_name(name) {
            return Err(format!(
                "`{name}` is not a valid unit name (use letters only, up to 24 characters)"
            ));
        }
        if lookup(name).is_some() {
            return Err(format!("`{name}` is already a unit"));
        }
        if reserved(name) {
            return Err(format!(
                "`{name}` is already used as a function, command or keyword"
            ));
        }
    }
    let to_i128 = |n: &BigInt| {
        n.to_i128()
            .ok_or_else(|| format!("the size of `{first}` is too large or too precise to store"))
    };
    if factor <= &BigRational::zero() {
        return Err("a unit must be a positive amount".into());
    }
    let leaked: Vec<&'static str> = names
        .iter()
        .map(|n| &*Box::leak(n.clone().into_boxed_str()))
        .collect();
    let def: &'static UnitDef = Box::leak(Box::new(UnitDef {
        names: Box::leak(leaked.into_boxed_slice()),
        dim,
        num: to_i128(factor.numer())?,
        den: to_i128(factor.denom())?,
        offset: None,
    }));
    USER_UNITS
        .write()
        .map_err(|_| "the unit table is unavailable".to_string())?
        .push(def);
    Ok(def)
}

/// Forgets a user-defined unit; built-in units cannot be removed. Returns whether it existed.
pub fn remove_user_unit(name: &str) -> Result<bool, String> {
    if UNITS.iter().any(|d| d.names.contains(&name)) {
        return Err(format!("`{name}` is a built-in unit and cannot be removed"));
    }
    let mut units = USER_UNITS
        .write()
        .map_err(|_| "the unit table is unavailable".to_string())?;
    let before = units.len();
    units.retain(|d| !d.names.contains(&name));
    Ok(units.len() != before)
}

fn base_def(index: usize) -> &'static UnitDef {
    let name = ["m", "kg", "s", "A", "K", "mol"][index];
    lookup(name).expect("base unit exists")
}

/// A product of unit powers, such as `m/s^2`.
#[derive(Debug, Clone)]
pub struct Unit {
    terms: Vec<(&'static UnitDef, i32)>,
}

/// Units are equal when they have the same terms, in any order.
impl PartialEq for Unit {
    fn eq(&self, other: &Self) -> bool {
        self.terms.len() == other.terms.len()
            && self
                .terms
                .iter()
                .all(|t| other.terms.iter().any(|o| o == t))
    }
}

impl Unit {
    pub fn of(def: &'static UnitDef) -> Self {
        Self {
            terms: vec![(def, 1)],
        }
    }

    pub fn from_terms(terms: Vec<(&'static UnitDef, i32)>) -> Self {
        let mut out: Vec<(&'static UnitDef, i32)> = Vec::new();
        for (def, exp) in terms {
            match out.iter_mut().find(|(d, _)| *d == def) {
                Some((_, e)) => *e += exp,
                None => out.push((def, exp)),
            }
        }
        out.retain(|(_, e)| *e != 0);
        Self { terms: out }
    }

    pub fn terms(&self) -> &[(&'static UnitDef, i32)] {
        &self.terms
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn dim(&self) -> Dim {
        let mut out = DIMENSIONLESS;
        for (def, exp) in &self.terms {
            for (o, d) in out.iter_mut().zip(def.dim) {
                *o += d * (*exp as i8);
            }
        }
        out
    }

    /// Factor converting one of this unit to coherent SI.
    pub fn factor(&self) -> BigRational {
        let mut out = BigRational::one();
        for (def, exp) in &self.terms {
            out *= pow_ratio(&def.factor(), *exp);
        }
        out
    }

    pub fn mul(&self, other: &Unit) -> Unit {
        Unit::from_terms(self.terms.iter().chain(&other.terms).cloned().collect())
    }

    pub fn div(&self, other: &Unit) -> Unit {
        self.mul(&other.powi(-1))
    }

    pub fn powi(&self, n: i32) -> Unit {
        Unit::from_terms(self.terms.iter().map(|(d, e)| (*d, e * n)).collect())
    }

    /// True for a single offset-scale unit such as degC.
    pub fn is_offset_scale(&self) -> bool {
        self.terms.iter().any(|(d, _)| d.offset.is_some())
    }

    /// Coherent SI base units for a dimension (for example `kg*m/s^2`).
    pub fn si_base(dim: &Dim) -> Unit {
        // Conventional order: kg, m, s, A, K, mol.
        Unit::from_terms(
            [1, 0, 2, 3, 4, 5]
                .into_iter()
                .filter(|i| dim[*i] != 0)
                .map(|i| (base_def(i), i32::from(dim[i])))
                .collect(),
        )
    }

    /// A named coherent unit (N, J, W, ...) with this unit's dimension, if one exists.
    pub fn named_coherent(dim: &Dim) -> Option<Unit> {
        DERIVED
            .iter()
            .filter_map(|n| lookup(n))
            .find(|d| d.dim == *dim)
            .map(Unit::of)
    }

    pub fn display(&self, unicode: bool) -> String {
        let dot = if unicode { "·" } else { "*" };
        let part = |(d, e): &(&UnitDef, i32)| {
            if e.abs() == 1 {
                d.symbol().to_string()
            } else {
                format!("{}^{}", d.symbol(), e.abs())
            }
        };
        let num: Vec<_> = self
            .terms
            .iter()
            .filter(|(_, e)| *e > 0)
            .map(part)
            .collect();
        let den: Vec<_> = self
            .terms
            .iter()
            .filter(|(_, e)| *e < 0)
            .map(part)
            .collect();
        let top = if num.is_empty() {
            "1".to_string()
        } else {
            num.join(dot)
        };
        match den.len() {
            0 => top,
            1 => format!("{top}/{}", den[0]),
            _ => format!("{top}/({})", den.join(dot)),
        }
    }
}

fn pow_ratio(base: &BigRational, exp: i32) -> BigRational {
    let k = exp.unsigned_abs();
    let n: BigInt = base.numer().pow(k);
    let d: BigInt = base.denom().pow(k);
    if exp < 0 {
        BigRational::new(d, n)
    } else {
        BigRational::new(n, d)
    }
}

/// Converts `value` expressed in `from` into `to`.
pub fn convert(value: &BigRational, from: &Unit, to: &Unit) -> Result<BigRational, EvalError> {
    if from.dim() != to.dim() {
        return Err(incompatible("convert", from, to));
    }
    if from.is_offset_scale() || to.is_offset_scale() {
        let single = |u: &Unit| u.terms.len() == 1 && u.terms[0].1 == 1;
        if !(single(from) && single(to)) {
            return Err(EvalError::Domain(
                "offset temperature scales (degC, degF) can only be converted directly, not combined with other units".into(),
            ));
        }
        let (f, t) = (from.terms[0].0, to.terms[0].0);
        let kelvin = value * f.factor() + f.offset();
        return Ok((kelvin - t.offset()) / t.factor());
    }
    Ok(value * from.factor() / to.factor())
}

pub fn incompatible(action: &str, a: &Unit, b: &Unit) -> EvalError {
    let mut message = format!(
        "cannot {action} {} ({}) {} {} ({})",
        dim_name(&a.dim()),
        a.display(false),
        if action == "convert" { "to" } else { "and" },
        dim_name(&b.dim()),
        b.display(false)
    );
    // `25 C` is 25 coulombs and `98 F` is 98 farads: point beginners at the temperature scales.
    let named = |unit: &Unit| matches!(unit.display(false).as_str(), "C" | "F");
    let temperature = |unit: &Unit| unit.dim() == TEMP;
    if (named(a) && temperature(b)) || (named(b) && temperature(a)) {
        message.push_str(". C means coulombs and F means farads; for temperatures write degC or degF, for example 25 degC to K");
    }
    EvalError::IncompatibleUnits(message)
}

/// Human name for a dimension, such as `force` or `length^2`.
pub fn dim_name(d: &Dim) -> String {
    const NAMED: &[(Dim, &str)] = &[
        (DIMENSIONLESS, "dimensionless"),
        (LEN, "length"),
        (MASS, "mass"),
        (TIME, "time"),
        (CUR, "current"),
        (TEMP, "temperature"),
        (MOL, "amount"),
        (dim(2, 0, 0, 0, 0, 0), "area"),
        (VOL, "volume"),
        (SPEED, "velocity"),
        (dim(1, 0, -2, 0, 0, 0), "acceleration"),
        (FORCE, "force"),
        (ENERGY, "energy"),
        (POWER, "power"),
        (PRESSURE, "pressure"),
        (FREQ, "frequency"),
        (CHARGE, "charge"),
        (VOLT, "voltage"),
        (OHM, "resistance"),
        (FARAD, "capacitance"),
        (dim(1, 1, -1, 0, 0, 0), "momentum"),
        (dim(-3, 1, 0, 0, 0, 0), "density"),
    ];
    if let Some((_, name)) = NAMED.iter().find(|(nd, _)| nd == d) {
        return (*name).to_string();
    }
    let symbols = ["L", "M", "T", "I", "Θ", "N", "J"];
    let parts: Vec<_> = d
        .iter()
        .zip(symbols)
        .filter(|(e, _)| **e != 0)
        .map(|(e, s)| {
            if *e == 1 {
                s.to_string()
            } else {
                format!("{s}^{e}")
            }
        })
        .collect();
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str) -> Unit {
        Unit::of(lookup(name).unwrap())
    }

    fn r(n: i64, d: i64) -> BigRational {
        BigRational::new(n.into(), d.into())
    }

    #[test]
    fn converts_exactly() {
        assert_eq!(
            convert(&r(5, 1), &unit("km"), &unit("m")).unwrap(),
            r(5000, 1)
        );
        assert_eq!(
            convert(&r(1, 1), &unit("mi"), &unit("ft")).unwrap(),
            r(5280, 1)
        );
        assert_eq!(
            convert(&r(1, 1), &unit("h"), &unit("s")).unwrap(),
            r(3600, 1)
        );
        assert_eq!(
            convert(&r(36, 1), &unit("kph"), &unit("mph")).unwrap(),
            r(31250, 1397)
        );
    }

    #[test]
    fn rejects_incompatible_dimensions() {
        let err = convert(&r(1, 1), &unit("kg"), &unit("m")).unwrap_err();
        assert!(err.to_string().contains("mass"));
    }

    #[test]
    fn temperature_scales_are_affine() {
        assert_eq!(
            convert(&r(100, 1), &unit("degC"), &unit("degF")).unwrap(),
            r(212, 1)
        );
        assert_eq!(
            convert(&r(32, 1), &unit("degF"), &unit("degC")).unwrap(),
            r(0, 1)
        );
        assert_eq!(
            convert(&r(0, 1), &unit("degC"), &unit("K")).unwrap(),
            r(27315, 100)
        );
    }

    #[test]
    fn dimension_arithmetic_and_naming() {
        let accel = unit("m").div(&unit("s").powi(2));
        assert_eq!(dim_name(&accel.dim()), "acceleration");
        assert_eq!(accel.display(false), "m/s^2");
        let force = unit("kg").mul(&accel);
        assert_eq!(
            Unit::named_coherent(&force.dim()).unwrap().display(false),
            "N"
        );
        assert_eq!(Unit::si_base(&force.dim()).display(false), "kg*m/s^2");
    }

    #[test]
    fn units_cancel() {
        let ratio = unit("km").div(&unit("km"));
        assert!(ratio.is_empty());
        assert_eq!(ratio.factor(), r(1, 1));
    }

    #[test]
    fn lookup_is_case_sensitive() {
        assert!(lookup("N").is_some());
        assert!(lookup("n").is_none());
        assert!(lookup("feet").is_some());
    }
}
