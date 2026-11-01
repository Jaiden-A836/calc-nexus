//! Formula library (physics and geometry) with givens, substitution and units.

/// A named formula that can be solved for any of its variables.
pub struct Formula {
    pub id: &'static str,
    pub title: &'static str,
}

static FORMULAS: &[Formula] = &[];

pub fn all() -> &'static [Formula] {
    FORMULAS
}

pub fn find(name: &str) -> Option<&'static Formula> {
    FORMULAS.iter().find(|f| f.id == name)
}
