//! Formula library (physics and geometry) with givens, substitution and units.
//!
//! Each formula lists the variables it relates, their expected units, and a
//! closed-form rearrangement for every variable that can be solved for. The
//! rearrangements are checked in tests against a consistent set of sample
//! values, and every answer is checked by substituting all values back into
//! the original equation.

use std::collections::BTreeMap;
use std::sync::RwLock;

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::Expr;
use crate::parser::{ParseOptions, parse};
use crate::render::expr_text;
use crate::solution::{Answer, Item, Op, Solution, Step, Verification};
use crate::units::{Dim, Unit, dim_name};
use crate::value::{Scalar, Value};
use crate::verify::close;

use super::algebra::{push_reduction, steps_solution};
use super::arithmetic::{Env, simplify as reduce_arithmetic};
use super::matrix::combine;

pub struct Var {
    pub symbol: &'static str,
    pub name: &'static str,
    /// Expected unit (empty for a plain number).
    pub unit: &'static str,
    /// Value used when the user does not give one, such as standard gravity.
    pub default: Option<&'static str>,
}

pub struct Formula {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub equation: &'static str,
    pub vars: &'static [Var],
    /// `(variable, expression)` pairs: how to find each solvable variable.
    pub solutions: &'static [(&'static str, &'static str)],
    /// Values that satisfy the equation, used to test the rearrangements.
    pub sample: &'static [(&'static str, f64)],
}

const fn v(symbol: &'static str, name: &'static str, unit: &'static str) -> Var {
    Var {
        symbol,
        name,
        unit,
        default: None,
    }
}

const G_STD: Var = Var {
    symbol: "g",
    name: "gravitational acceleration",
    unit: "m/s^2",
    default: Some("9.80665 m/s^2"),
};

static FORMULAS: &[Formula] = &[
    // ----- kinematics -----
    Formula {
        id: "velocity",
        title: "Final velocity with constant acceleration",
        category: "motion",
        equation: "v = u + a*t",
        vars: &[
            v("v", "final velocity", "m/s"),
            v("u", "initial velocity", "m/s"),
            v("a", "acceleration", "m/s^2"),
            v("t", "time", "s"),
        ],
        solutions: &[
            ("v", "u + a*t"),
            ("u", "v - a*t"),
            ("a", "(v - u)/t"),
            ("t", "(v - u)/a"),
        ],
        sample: &[("v", 20.0), ("u", 5.0), ("a", 3.0), ("t", 5.0)],
    },
    Formula {
        id: "displacement",
        title: "Displacement with constant acceleration",
        category: "motion",
        equation: "s = u*t + a*t^2/2",
        vars: &[
            v("s", "displacement", "m"),
            v("u", "initial velocity", "m/s"),
            v("a", "acceleration", "m/s^2"),
            v("t", "time", "s"),
        ],
        solutions: &[
            ("s", "u*t + a*t^2/2"),
            ("u", "(s - a*t^2/2)/t"),
            ("a", "2*(s - u*t)/t^2"),
        ],
        sample: &[("s", 62.5), ("u", 5.0), ("a", 3.0), ("t", 5.0)],
    },
    Formula {
        id: "velocity_squared",
        title: "Velocity from displacement (no time)",
        category: "motion",
        equation: "v^2 = u^2 + 2*a*s",
        vars: &[
            v("v", "final velocity", "m/s"),
            v("u", "initial velocity", "m/s"),
            v("a", "acceleration", "m/s^2"),
            v("s", "displacement", "m"),
        ],
        solutions: &[
            ("v", "sqrt(u^2 + 2*a*s)"),
            ("u", "sqrt(v^2 - 2*a*s)"),
            ("a", "(v^2 - u^2)/(2*s)"),
            ("s", "(v^2 - u^2)/(2*a)"),
        ],
        sample: &[("v", 20.0), ("u", 10.0), ("a", 3.0), ("s", 50.0)],
    },
    Formula {
        id: "speed",
        title: "Average speed",
        category: "motion",
        equation: "v = d/t",
        vars: &[
            v("v", "average speed", "m/s"),
            v("d", "distance", "m"),
            v("t", "time", "s"),
        ],
        solutions: &[("v", "d/t"), ("d", "v*t"), ("t", "d/v")],
        sample: &[("v", 12.0), ("d", 60.0), ("t", 5.0)],
    },
    Formula {
        id: "freefall_velocity",
        title: "Speed of a falling object",
        category: "motion",
        equation: "v = g*t",
        vars: &[v("v", "speed", "m/s"), G_STD, v("t", "time", "s")],
        solutions: &[("v", "g*t"), ("t", "v/g")],
        sample: &[("v", 49.0), ("g", 9.8), ("t", 5.0)],
    },
    Formula {
        id: "freefall_height",
        title: "Distance fallen from rest",
        category: "motion",
        equation: "h = g*t^2/2",
        vars: &[v("h", "height fallen", "m"), G_STD, v("t", "time", "s")],
        solutions: &[("h", "g*t^2/2"), ("t", "sqrt(2*h/g)")],
        sample: &[("h", 122.5), ("g", 9.8), ("t", 5.0)],
    },
    // ----- forces -----
    Formula {
        id: "newton2",
        title: "Newton's second law",
        category: "force",
        equation: "F = m*a",
        vars: &[
            v("F", "net force", "N"),
            v("m", "mass", "kg"),
            v("a", "acceleration", "m/s^2"),
        ],
        solutions: &[("F", "m*a"), ("m", "F/a"), ("a", "F/m")],
        sample: &[("F", 10.0), ("m", 5.0), ("a", 2.0)],
    },
    Formula {
        id: "weight",
        title: "Weight",
        category: "force",
        equation: "W = m*g",
        vars: &[v("W", "weight", "N"), v("m", "mass", "kg"), G_STD],
        solutions: &[("W", "m*g"), ("m", "W/g")],
        sample: &[("W", 49.0), ("m", 5.0), ("g", 9.8)],
    },
    Formula {
        id: "friction",
        title: "Friction force",
        category: "force",
        equation: "f = mu*N",
        vars: &[
            v("f", "friction force", "N"),
            v("mu", "coefficient of friction", ""),
            v("N", "normal force", "N"),
        ],
        solutions: &[("f", "mu*N"), ("mu", "f/N"), ("N", "f/mu")],
        sample: &[("f", 12.0), ("mu", 0.4), ("N", 30.0)],
    },
    Formula {
        id: "hooke",
        title: "Hooke's law (spring force)",
        category: "force",
        equation: "F = k*x",
        vars: &[
            v("F", "spring force", "N"),
            v("k", "spring constant", "N/m"),
            v("x", "extension", "m"),
        ],
        solutions: &[("F", "k*x"), ("k", "F/x"), ("x", "F/k")],
        sample: &[("F", 20.0), ("k", 200.0), ("x", 0.1)],
    },
    Formula {
        id: "centripetal",
        title: "Centripetal force",
        category: "force",
        equation: "F = m*v^2/r",
        vars: &[
            v("F", "centripetal force", "N"),
            v("m", "mass", "kg"),
            v("v", "speed", "m/s"),
            v("r", "radius", "m"),
        ],
        solutions: &[
            ("F", "m*v^2/r"),
            ("m", "F*r/v^2"),
            ("r", "m*v^2/F"),
            ("v", "sqrt(F*r/m)"),
        ],
        sample: &[("F", 50.0), ("m", 2.0), ("v", 5.0), ("r", 1.0)],
    },
    Formula {
        id: "gravitation",
        title: "Newton's law of gravitation",
        category: "force",
        equation: "F = G*m1*m2/r^2",
        vars: &[
            v("F", "gravitational force", "N"),
            Var {
                symbol: "G",
                name: "gravitational constant",
                unit: "N*m^2/kg^2",
                default: Some("6.6743e-11 N*m^2/kg^2"),
            },
            v("m1", "first mass", "kg"),
            v("m2", "second mass", "kg"),
            v("r", "distance between centres", "m"),
        ],
        solutions: &[
            ("F", "G*m1*m2/r^2"),
            ("m1", "F*r^2/(G*m2)"),
            ("m2", "F*r^2/(G*m1)"),
            ("r", "sqrt(G*m1*m2/F)"),
        ],
        sample: &[("F", 4.0), ("G", 1.0), ("m1", 2.0), ("m2", 8.0), ("r", 2.0)],
    },
    // ----- work, energy, power -----
    Formula {
        id: "work",
        title: "Work done by a constant force",
        category: "energy",
        equation: "W = F*d",
        vars: &[
            v("W", "work", "J"),
            v("F", "force along the motion", "N"),
            v("d", "distance", "m"),
        ],
        solutions: &[("W", "F*d"), ("F", "W/d"), ("d", "W/F")],
        sample: &[("W", 60.0), ("F", 12.0), ("d", 5.0)],
    },
    Formula {
        id: "kinetic_energy",
        title: "Kinetic energy",
        category: "energy",
        equation: "KE = m*v^2/2",
        vars: &[
            v("KE", "kinetic energy", "J"),
            v("m", "mass", "kg"),
            v("v", "speed", "m/s"),
        ],
        solutions: &[("KE", "m*v^2/2"), ("m", "2*KE/v^2"), ("v", "sqrt(2*KE/m)")],
        sample: &[("KE", 25.0), ("m", 2.0), ("v", 5.0)],
    },
    Formula {
        id: "potential_energy",
        title: "Gravitational potential energy",
        category: "energy",
        equation: "PE = m*g*h",
        vars: &[
            v("PE", "potential energy", "J"),
            v("m", "mass", "kg"),
            G_STD,
            v("h", "height", "m"),
        ],
        solutions: &[("PE", "m*g*h"), ("m", "PE/(g*h)"), ("h", "PE/(m*g)")],
        sample: &[("PE", 98.0), ("m", 2.0), ("g", 9.8), ("h", 5.0)],
    },
    Formula {
        id: "power",
        title: "Power as work over time",
        category: "energy",
        equation: "P = W/t",
        vars: &[
            v("P", "power", "W"),
            v("W", "work", "J"),
            v("t", "time", "s"),
        ],
        solutions: &[("P", "W/t"), ("W", "P*t"), ("t", "W/P")],
        sample: &[("P", 20.0), ("W", 100.0), ("t", 5.0)],
    },
    Formula {
        id: "power_force",
        title: "Power from force and velocity",
        category: "energy",
        equation: "P = F*v",
        vars: &[
            v("P", "power", "W"),
            v("F", "force", "N"),
            v("v", "speed", "m/s"),
        ],
        solutions: &[("P", "F*v"), ("F", "P/v"), ("v", "P/F")],
        sample: &[("P", 60.0), ("F", 12.0), ("v", 5.0)],
    },
    // ----- momentum -----
    Formula {
        id: "momentum",
        title: "Linear momentum",
        category: "momentum",
        equation: "p = m*v",
        vars: &[
            v("p", "momentum", "kg*m/s"),
            v("m", "mass", "kg"),
            v("v", "velocity", "m/s"),
        ],
        solutions: &[("p", "m*v"), ("m", "p/v"), ("v", "p/m")],
        sample: &[("p", 15.0), ("m", 3.0), ("v", 5.0)],
    },
    Formula {
        id: "impulse",
        title: "Impulse of a constant force",
        category: "momentum",
        equation: "J = F*t",
        vars: &[
            v("J", "impulse", "kg*m/s"),
            v("F", "force", "N"),
            v("t", "time", "s"),
        ],
        solutions: &[("J", "F*t"), ("F", "J/t"), ("t", "J/F")],
        sample: &[("J", 40.0), ("F", 8.0), ("t", 5.0)],
    },
    // ----- electricity -----
    Formula {
        id: "ohm",
        title: "Ohm's law",
        category: "electricity",
        equation: "V = I*R",
        vars: &[
            v("V", "voltage", "V"),
            v("I", "current", "A"),
            v("R", "resistance", "ohm"),
        ],
        solutions: &[("V", "I*R"), ("I", "V/R"), ("R", "V/I")],
        sample: &[("V", 12.0), ("I", 3.0), ("R", 4.0)],
    },
    Formula {
        id: "electric_power",
        title: "Electrical power",
        category: "electricity",
        equation: "P = V*I",
        vars: &[
            v("P", "power", "W"),
            v("V", "voltage", "V"),
            v("I", "current", "A"),
        ],
        solutions: &[("P", "V*I"), ("V", "P/I"), ("I", "P/V")],
        sample: &[("P", 36.0), ("V", 12.0), ("I", 3.0)],
    },
    Formula {
        id: "charge",
        title: "Charge moved by a current",
        category: "electricity",
        equation: "Q = I*t",
        vars: &[
            v("Q", "charge", "C"),
            v("I", "current", "A"),
            v("t", "time", "s"),
        ],
        solutions: &[("Q", "I*t"), ("I", "Q/t"), ("t", "Q/I")],
        sample: &[("Q", 15.0), ("I", 3.0), ("t", 5.0)],
    },
    Formula {
        id: "resistors_series",
        title: "Two resistors in series",
        category: "electricity",
        equation: "R = R1 + R2",
        vars: &[
            v("R", "total resistance", "ohm"),
            v("R1", "first resistance", "ohm"),
            v("R2", "second resistance", "ohm"),
        ],
        solutions: &[("R", "R1 + R2"), ("R1", "R - R2"), ("R2", "R - R1")],
        sample: &[("R", 10.0), ("R1", 4.0), ("R2", 6.0)],
    },
    Formula {
        id: "resistors_parallel",
        title: "Two resistors in parallel",
        category: "electricity",
        equation: "R = R1*R2/(R1 + R2)",
        vars: &[
            v("R", "total resistance", "ohm"),
            v("R1", "first resistance", "ohm"),
            v("R2", "second resistance", "ohm"),
        ],
        solutions: &[
            ("R", "R1*R2/(R1 + R2)"),
            ("R1", "R*R2/(R2 - R)"),
            ("R2", "R*R1/(R1 - R)"),
        ],
        sample: &[("R", 2.4), ("R1", 4.0), ("R2", 6.0)],
    },
    // ----- geometry -----
    Formula {
        id: "circle_area",
        title: "Area of a circle",
        category: "geometry",
        equation: "A = pi*r^2",
        vars: &[v("A", "area", "m^2"), v("r", "radius", "m")],
        solutions: &[("A", "pi*r^2"), ("r", "sqrt(A/pi)")],
        sample: &[("A", std::f64::consts::PI * 9.0), ("r", 3.0)],
    },
    Formula {
        id: "circumference",
        title: "Circumference of a circle",
        category: "geometry",
        equation: "C = 2*pi*r",
        vars: &[v("C", "circumference", "m"), v("r", "radius", "m")],
        solutions: &[("C", "2*pi*r"), ("r", "C/(2*pi)")],
        sample: &[("C", 2.0 * std::f64::consts::PI * 3.0), ("r", 3.0)],
    },
    Formula {
        id: "rectangle_area",
        title: "Area of a rectangle",
        category: "geometry",
        equation: "A = l*w",
        vars: &[
            v("A", "area", "m^2"),
            v("l", "length", "m"),
            v("w", "width", "m"),
        ],
        solutions: &[("A", "l*w"), ("l", "A/w"), ("w", "A/l")],
        sample: &[("A", 24.0), ("l", 6.0), ("w", 4.0)],
    },
    Formula {
        id: "rectangle_perimeter",
        title: "Perimeter of a rectangle",
        category: "geometry",
        equation: "P = 2*(l + w)",
        vars: &[
            v("P", "perimeter", "m"),
            v("l", "length", "m"),
            v("w", "width", "m"),
        ],
        solutions: &[("P", "2*(l + w)"), ("l", "P/2 - w"), ("w", "P/2 - l")],
        sample: &[("P", 20.0), ("l", 6.0), ("w", 4.0)],
    },
    Formula {
        id: "triangle_area",
        title: "Area of a triangle",
        category: "geometry",
        equation: "A = b*h/2",
        vars: &[
            v("A", "area", "m^2"),
            v("b", "base", "m"),
            v("h", "height", "m"),
        ],
        solutions: &[("A", "b*h/2"), ("b", "2*A/h"), ("h", "2*A/b")],
        sample: &[("A", 12.0), ("b", 6.0), ("h", 4.0)],
    },
    Formula {
        id: "heron",
        title: "Area of a triangle from its three sides (Heron)",
        category: "geometry",
        equation: "A = sqrt(((a + b + c)/2)*((a + b + c)/2 - a)*((a + b + c)/2 - b)*((a + b + c)/2 - c))",
        vars: &[
            v("A", "area", "m^2"),
            v("a", "side a", "m"),
            v("b", "side b", "m"),
            v("c", "side c", "m"),
        ],
        solutions: &[(
            "A",
            "sqrt(((a + b + c)/2)*((a + b + c)/2 - a)*((a + b + c)/2 - b)*((a + b + c)/2 - c))",
        )],
        sample: &[("A", 6.0), ("a", 3.0), ("b", 4.0), ("c", 5.0)],
    },
    Formula {
        id: "pythagoras",
        title: "Pythagorean theorem",
        category: "geometry",
        equation: "c^2 = a^2 + b^2",
        vars: &[
            v("c", "hypotenuse", "m"),
            v("a", "leg a", "m"),
            v("b", "leg b", "m"),
        ],
        solutions: &[
            ("c", "sqrt(a^2 + b^2)"),
            ("a", "sqrt(c^2 - b^2)"),
            ("b", "sqrt(c^2 - a^2)"),
        ],
        sample: &[("c", 5.0), ("a", 3.0), ("b", 4.0)],
    },
    Formula {
        id: "trapezoid_area",
        title: "Area of a trapezoid",
        category: "geometry",
        equation: "A = (a + b)*h/2",
        vars: &[
            v("A", "area", "m^2"),
            v("a", "first parallel side", "m"),
            v("b", "second parallel side", "m"),
            v("h", "height", "m"),
        ],
        solutions: &[("A", "(a + b)*h/2"), ("h", "2*A/(a + b)")],
        sample: &[("A", 20.0), ("a", 3.0), ("b", 7.0), ("h", 4.0)],
    },
    Formula {
        id: "sphere_volume",
        title: "Volume of a sphere",
        category: "geometry",
        equation: "V = 4*pi*r^3/3",
        vars: &[v("V", "volume", "m^3"), v("r", "radius", "m")],
        solutions: &[("V", "4*pi*r^3/3"), ("r", "cbrt(3*V/(4*pi))")],
        sample: &[("V", 4.0 * std::f64::consts::PI * 8.0 / 3.0), ("r", 2.0)],
    },
    Formula {
        id: "sphere_area",
        title: "Surface area of a sphere",
        category: "geometry",
        equation: "A = 4*pi*r^2",
        vars: &[v("A", "surface area", "m^2"), v("r", "radius", "m")],
        solutions: &[("A", "4*pi*r^2"), ("r", "sqrt(A/(4*pi))")],
        sample: &[("A", 4.0 * std::f64::consts::PI * 4.0), ("r", 2.0)],
    },
    Formula {
        id: "cylinder_volume",
        title: "Volume of a cylinder",
        category: "geometry",
        equation: "V = pi*r^2*h",
        vars: &[
            v("V", "volume", "m^3"),
            v("r", "radius", "m"),
            v("h", "height", "m"),
        ],
        solutions: &[
            ("V", "pi*r^2*h"),
            ("h", "V/(pi*r^2)"),
            ("r", "sqrt(V/(pi*h))"),
        ],
        sample: &[
            ("V", std::f64::consts::PI * 4.0 * 5.0),
            ("r", 2.0),
            ("h", 5.0),
        ],
    },
    Formula {
        id: "cone_volume",
        title: "Volume of a cone",
        category: "geometry",
        equation: "V = pi*r^2*h/3",
        vars: &[
            v("V", "volume", "m^3"),
            v("r", "radius", "m"),
            v("h", "height", "m"),
        ],
        solutions: &[
            ("V", "pi*r^2*h/3"),
            ("h", "3*V/(pi*r^2)"),
            ("r", "sqrt(3*V/(pi*h))"),
        ],
        sample: &[
            ("V", std::f64::consts::PI * 4.0 * 6.0 / 3.0),
            ("r", 2.0),
            ("h", 6.0),
        ],
    },
    Formula {
        id: "box_volume",
        title: "Volume of a box",
        category: "geometry",
        equation: "V = l*w*h",
        vars: &[
            v("V", "volume", "m^3"),
            v("l", "length", "m"),
            v("w", "width", "m"),
            v("h", "height", "m"),
        ],
        solutions: &[
            ("V", "l*w*h"),
            ("l", "V/(w*h)"),
            ("w", "V/(l*h)"),
            ("h", "V/(l*w)"),
        ],
        sample: &[("V", 24.0), ("l", 4.0), ("w", 3.0), ("h", 2.0)],
    },
    Formula {
        id: "ideal_gas",
        title: "Ideal gas law",
        category: "chemistry",
        equation: "P*V = n*R*T",
        vars: &[
            v("P", "pressure", "Pa"),
            v("V", "volume", "m^3"),
            v("n", "amount of gas", "mol"),
            Var {
                symbol: "R",
                name: "gas constant",
                unit: "J/mol/K",
                default: Some("8.314462618 J/mol/K"),
            },
            v("T", "temperature", "K"),
        ],
        solutions: &[
            ("P", "n*R*T/V"),
            ("V", "n*R*T/P"),
            ("n", "P*V/(R*T)"),
            ("T", "P*V/(n*R)"),
        ],
        sample: &[
            ("P", 100000.0),
            ("V", 0.049884),
            ("n", 2.0),
            ("R", 8.314),
            ("T", 300.0),
        ],
    },
    Formula {
        id: "boyle",
        title: "Boyle's law (constant temperature)",
        category: "chemistry",
        equation: "P1*V1 = P2*V2",
        vars: &[
            v("P1", "initial pressure", "Pa"),
            v("V1", "initial volume", "m^3"),
            v("P2", "final pressure", "Pa"),
            v("V2", "final volume", "m^3"),
        ],
        solutions: &[
            ("P1", "P2*V2/V1"),
            ("V1", "P2*V2/P1"),
            ("P2", "P1*V1/V2"),
            ("V2", "P1*V1/P2"),
        ],
        sample: &[("P1", 100.0), ("V1", 2.0), ("P2", 50.0), ("V2", 4.0)],
    },
    Formula {
        id: "combined_gas",
        title: "Combined gas law",
        category: "chemistry",
        equation: "P1*V1/T1 = P2*V2/T2",
        vars: &[
            v("P1", "initial pressure", "Pa"),
            v("V1", "initial volume", "m^3"),
            v("T1", "initial temperature", "K"),
            v("P2", "final pressure", "Pa"),
            v("V2", "final volume", "m^3"),
            v("T2", "final temperature", "K"),
        ],
        solutions: &[
            ("P1", "P2*V2*T1/(T2*V1)"),
            ("V1", "P2*V2*T1/(T2*P1)"),
            ("T1", "P1*V1*T2/(P2*V2)"),
            ("P2", "P1*V1*T2/(T1*V2)"),
            ("V2", "P1*V1*T2/(T1*P2)"),
            ("T2", "P2*V2*T1/(P1*V1)"),
        ],
        sample: &[
            ("P1", 100.0),
            ("V1", 2.0),
            ("T1", 300.0),
            ("P2", 200.0),
            ("V2", 1.5),
            ("T2", 450.0),
        ],
    },
    Formula {
        id: "molarity",
        title: "Molarity (concentration)",
        category: "chemistry",
        equation: "c = n/V",
        vars: &[
            v("c", "concentration", "mol/L"),
            v("n", "amount of solute", "mol"),
            v("V", "volume of solution", "L"),
        ],
        solutions: &[("c", "n/V"), ("n", "c*V"), ("V", "n/c")],
        sample: &[("c", 2.0), ("n", 1.0), ("V", 0.5)],
    },
    Formula {
        id: "amount",
        title: "Moles from mass and molar mass",
        category: "chemistry",
        equation: "n = m/M",
        vars: &[
            v("n", "amount", "mol"),
            v("m", "mass", "g"),
            v("M", "molar mass", "g/mol"),
        ],
        solutions: &[("n", "m/M"), ("m", "n*M"), ("M", "m/n")],
        sample: &[("n", 2.0), ("m", 36.0), ("M", 18.0)],
    },
    Formula {
        id: "dilution",
        title: "Dilution",
        category: "chemistry",
        equation: "c1*V1 = c2*V2",
        vars: &[
            v("c1", "initial concentration", "mol/L"),
            v("V1", "initial volume", "L"),
            v("c2", "final concentration", "mol/L"),
            v("V2", "final volume", "L"),
        ],
        solutions: &[
            ("c1", "c2*V2/V1"),
            ("V1", "c2*V2/c1"),
            ("c2", "c1*V1/V2"),
            ("V2", "c1*V1/c2"),
        ],
        sample: &[("c1", 2.0), ("V1", 0.5), ("c2", 1.0), ("V2", 1.0)],
    },
    Formula {
        id: "density",
        title: "Density",
        category: "chemistry",
        equation: "rho = m/V",
        vars: &[
            v("rho", "density", "kg/m^3"),
            v("m", "mass", "kg"),
            v("V", "volume", "m^3"),
        ],
        solutions: &[("rho", "m/V"), ("m", "rho*V"), ("V", "m/rho")],
        sample: &[("rho", 1000.0), ("m", 5.0), ("V", 0.005)],
    },
    Formula {
        id: "specific_heat",
        title: "Heat needed to change temperature",
        category: "energy",
        equation: "Q = m*c*dT",
        vars: &[
            v("Q", "heat", "J"),
            v("m", "mass", "kg"),
            v("c", "specific heat", "J/kg/K"),
            v("dT", "temperature change", "K"),
        ],
        solutions: &[
            ("Q", "m*c*dT"),
            ("m", "Q/(c*dT)"),
            ("c", "Q/(m*dT)"),
            ("dT", "Q/(m*c)"),
        ],
        sample: &[("Q", 84000.0), ("m", 2.0), ("c", 4200.0), ("dT", 10.0)],
    },
    Formula {
        id: "wave_speed",
        title: "Wave speed",
        category: "waves",
        equation: "v = f*wl",
        vars: &[
            v("v", "wave speed", "m/s"),
            v("f", "frequency", "Hz"),
            v("wl", "wavelength", "m"),
        ],
        solutions: &[("v", "f*wl"), ("f", "v/wl"), ("wl", "v/f")],
        sample: &[("v", 340.0), ("f", 170.0), ("wl", 2.0)],
    },
    Formula {
        id: "photon_energy",
        title: "Photon energy",
        category: "waves",
        equation: "E = h*f",
        vars: &[
            v("E", "energy", "J"),
            Var {
                symbol: "h",
                name: "Planck constant",
                unit: "J*s",
                default: Some("6.62607015e-34 J*s"),
            },
            v("f", "frequency", "Hz"),
        ],
        solutions: &[("E", "h*f"), ("f", "E/h")],
        sample: &[
            ("E", 6.62607015e-19),
            ("h", 6.62607015e-34),
            ("f", 1000000000000000.0),
        ],
    },
    Formula {
        id: "mass_energy",
        title: "Mass-energy equivalence",
        category: "energy",
        equation: "E = m*c^2",
        vars: &[
            v("E", "energy", "J"),
            v("m", "mass", "kg"),
            Var {
                symbol: "c",
                name: "speed of light",
                unit: "m/s",
                default: Some("299792458 m/s"),
            },
        ],
        solutions: &[("E", "m*c^2"), ("m", "E/c^2")],
        sample: &[("E", 9e+16), ("m", 1.0), ("c", 300000000.0)],
    },
    Formula {
        id: "coulomb",
        title: "Coulomb's law",
        category: "electricity",
        equation: "F = k*q1*q2/r^2",
        vars: &[
            v("F", "force", "N"),
            Var {
                symbol: "k",
                name: "Coulomb constant",
                unit: "N*m^2/C^2",
                default: Some("8.9875517923e9 N*m^2/C^2"),
            },
            v("q1", "first charge", "C"),
            v("q2", "second charge", "C"),
            v("r", "distance", "m"),
        ],
        solutions: &[
            ("F", "k*q1*q2/r^2"),
            ("q1", "F*r^2/(k*q2)"),
            ("q2", "F*r^2/(k*q1)"),
            ("r", "sqrt(k*q1*q2/F)"),
        ],
        sample: &[
            ("F", 0.002),
            ("k", 9000000000.0),
            ("q1", 1e-06),
            ("q2", 2e-06),
            ("r", 3.0),
        ],
    },
    Formula {
        id: "thin_lens",
        title: "Thin lens equation",
        category: "waves",
        equation: "f = u*v/(u+v)",
        vars: &[
            v("f", "focal length", "m"),
            v("u", "object distance", "m"),
            v("v", "image distance", "m"),
        ],
        solutions: &[("f", "u*v/(u+v)"), ("u", "f*v/(v-f)"), ("v", "f*u/(u-f)")],
        sample: &[("f", 2.0), ("u", 3.0), ("v", 6.0)],
    },
    Formula {
        id: "pendulum",
        title: "Pendulum period",
        category: "motion",
        equation: "T = 2*pi*sqrt(L/g)",
        vars: &[v("T", "period", "s"), v("L", "length", "m"), G_STD],
        solutions: &[("T", "2*pi*sqrt(L/g)"), ("L", "g*(T/(2*pi))^2")],
        sample: &[("T", 2.007089923154493), ("L", 1.0), ("g", 9.8)],
    },
    Formula {
        id: "photon_wavelength",
        title: "Photon energy from its wavelength",
        category: "waves",
        equation: "E = h*c/wl",
        vars: &[
            v("E", "energy", "J"),
            Var {
                symbol: "h",
                name: "Planck constant",
                unit: "J*s",
                default: Some("6.62607015e-34 J*s"),
            },
            Var {
                symbol: "c",
                name: "speed of light",
                unit: "m/s",
                default: Some("299792458 m/s"),
            },
            v("wl", "wavelength", "m"),
        ],
        solutions: &[("E", "h*c/wl"), ("wl", "h*c/E")],
        sample: &[("E", 6.0), ("h", 2.0), ("c", 3.0), ("wl", 1.0)],
    },
    Formula {
        id: "pressure",
        title: "Pressure from force and area",
        category: "force",
        equation: "P = F/A",
        vars: &[
            v("P", "pressure", "Pa"),
            v("F", "force", "N"),
            v("A", "area", "m^2"),
        ],
        solutions: &[("P", "F/A"), ("F", "P*A"), ("A", "F/P")],
        sample: &[("P", 50.0), ("F", 100.0), ("A", 2.0)],
    },
    Formula {
        id: "buoyancy",
        title: "Buoyant force (Archimedes)",
        category: "force",
        equation: "F = rho*g*V",
        vars: &[
            v("F", "buoyant force", "N"),
            v("rho", "fluid density", "kg/m^3"),
            G_STD,
            v("V", "displaced volume", "m^3"),
        ],
        solutions: &[("F", "rho*g*V"), ("rho", "F/(g*V)"), ("V", "F/(rho*g)")],
        sample: &[("F", 19600.0), ("rho", 1000.0), ("g", 9.8), ("V", 2.0)],
    },
    Formula {
        id: "torque",
        title: "Torque",
        category: "force",
        equation: "tau = r*F",
        vars: &[
            v("tau", "torque", "N*m"),
            v("r", "lever arm", "m"),
            v("F", "force", "N"),
        ],
        solutions: &[("tau", "r*F"), ("r", "tau/F"), ("F", "tau/r")],
        sample: &[("tau", 12.0), ("r", 3.0), ("F", 4.0)],
    },
    Formula {
        id: "escape_velocity",
        title: "Escape velocity",
        category: "force",
        equation: "v = sqrt(2*G*M/r)",
        vars: &[
            v("v", "escape velocity", "m/s"),
            Var {
                symbol: "G",
                name: "gravitational constant",
                unit: "N*m^2/kg^2",
                default: Some("6.6743e-11 N*m^2/kg^2"),
            },
            v("M", "mass of the body", "kg"),
            v("r", "distance from its centre", "m"),
        ],
        solutions: &[
            ("v", "sqrt(2*G*M/r)"),
            ("M", "v^2*r/(2*G)"),
            ("r", "2*G*M/v^2"),
        ],
        sample: &[("v", 2.0), ("G", 1.0), ("M", 2.0), ("r", 1.0)],
    },
    Formula {
        id: "capacitor_energy",
        title: "Energy stored in a capacitor",
        category: "electricity",
        equation: "E = Cp*V^2/2",
        vars: &[
            v("E", "energy", "J"),
            v("Cp", "capacitance", "F"),
            v("V", "voltage", "V"),
        ],
        solutions: &[("E", "Cp*V^2/2"), ("Cp", "2*E/V^2"), ("V", "sqrt(2*E/Cp)")],
        sample: &[("E", 0.05), ("Cp", 0.001), ("V", 10.0)],
    },
    Formula {
        id: "capacitance",
        title: "Charge on a capacitor",
        category: "electricity",
        equation: "Q = Cp*V",
        vars: &[
            v("Q", "charge", "C"),
            v("Cp", "capacitance", "F"),
            v("V", "voltage", "V"),
        ],
        solutions: &[("Q", "Cp*V"), ("Cp", "Q/V"), ("V", "Q/Cp")],
        sample: &[("Q", 0.01), ("Cp", 0.001), ("V", 10.0)],
    },
    Formula {
        id: "de_broglie",
        title: "de Broglie wavelength",
        category: "waves",
        equation: "wl = h/(m*v)",
        vars: &[
            v("wl", "wavelength", "m"),
            Var {
                symbol: "h",
                name: "Planck constant",
                unit: "J*s",
                default: Some("6.62607015e-34 J*s"),
            },
            v("m", "mass", "kg"),
            v("v", "speed", "m/s"),
        ],
        solutions: &[("wl", "h/(m*v)"), ("m", "h/(wl*v)"), ("v", "h/(wl*m)")],
        sample: &[("wl", 1.0), ("h", 6.0), ("m", 2.0), ("v", 3.0)],
    },
    Formula {
        id: "latent_heat",
        title: "Heat for a change of state",
        category: "chemistry",
        equation: "Q = m*L",
        vars: &[
            v("Q", "heat", "J"),
            v("m", "mass", "kg"),
            v("L", "latent heat", "J/kg"),
        ],
        solutions: &[("Q", "m*L"), ("m", "Q/L"), ("L", "Q/m")],
        sample: &[("Q", 600.0), ("m", 2.0), ("L", 300.0)],
    },
    Formula {
        id: "charles",
        title: "Charles's law (constant pressure)",
        category: "chemistry",
        equation: "V1/T1 = V2/T2",
        vars: &[
            v("V1", "initial volume", "m^3"),
            v("T1", "initial temperature", "K"),
            v("V2", "final volume", "m^3"),
            v("T2", "final temperature", "K"),
        ],
        solutions: &[
            ("V1", "V2*T1/T2"),
            ("T1", "V1*T2/V2"),
            ("V2", "V1*T2/T1"),
            ("T2", "V2*T1/V1"),
        ],
        sample: &[("V1", 2.0), ("T1", 300.0), ("V2", 4.0), ("T2", 600.0)],
    },
    Formula {
        id: "gay_lussac",
        title: "Gay-Lussac's law (constant volume)",
        category: "chemistry",
        equation: "P1/T1 = P2/T2",
        vars: &[
            v("P1", "initial pressure", "Pa"),
            v("T1", "initial temperature", "K"),
            v("P2", "final pressure", "Pa"),
            v("T2", "final temperature", "K"),
        ],
        solutions: &[
            ("P1", "P2*T1/T2"),
            ("T1", "P1*T2/P2"),
            ("P2", "P1*T2/T1"),
            ("T2", "P2*T1/P1"),
        ],
        sample: &[("P1", 100.0), ("T1", 300.0), ("P2", 200.0), ("T2", 600.0)],
    },
    Formula {
        id: "compound_interest",
        title: "Compound growth (interest, populations)",
        category: "math",
        equation: "A = P*(1 + r)^n",
        vars: &[
            v("A", "final amount", ""),
            v("P", "starting amount", ""),
            v("r", "rate per period (0.05 = 5%)", ""),
            v("n", "number of periods", ""),
        ],
        solutions: &[
            ("A", "P*(1 + r)^n"),
            ("P", "A/(1 + r)^n"),
            ("r", "(A/P)^(1/n) - 1"),
            ("n", "ln(A/P)/ln(1 + r)"),
        ],
        sample: &[("A", 121.0), ("P", 100.0), ("r", 0.1), ("n", 2.0)],
    },
    Formula {
        id: "arithmetic_sum",
        title: "Sum of an arithmetic sequence",
        category: "math",
        equation: "S = n*(a1 + an)/2",
        vars: &[
            v("S", "sum", ""),
            v("n", "number of terms", ""),
            v("a1", "first term", ""),
            v("an", "last term", ""),
        ],
        solutions: &[
            ("S", "n*(a1 + an)/2"),
            ("n", "2*S/(a1 + an)"),
            ("a1", "2*S/n - an"),
            ("an", "2*S/n - a1"),
        ],
        sample: &[("S", 55.0), ("n", 10.0), ("a1", 1.0), ("an", 10.0)],
    },
    Formula {
        id: "distance",
        title: "Distance between two points",
        category: "geometry",
        equation: "d = sqrt((x2 - x1)^2 + (y2 - y1)^2)",
        vars: &[
            v("d", "distance", ""),
            v("x1", "x of the first point", ""),
            v("y1", "y of the first point", ""),
            v("x2", "x of the second point", ""),
            v("y2", "y of the second point", ""),
        ],
        solutions: &[("d", "sqrt((x2 - x1)^2 + (y2 - y1)^2)")],
        sample: &[
            ("d", 5.0),
            ("x1", 0.0),
            ("y1", 0.0),
            ("x2", 3.0),
            ("y2", 4.0),
        ],
    },
    Formula {
        id: "slope",
        title: "Slope of a line through two points",
        category: "geometry",
        equation: "m = (y2 - y1)/(x2 - x1)",
        vars: &[
            v("m", "slope", ""),
            v("x1", "x of the first point", ""),
            v("y1", "y of the first point", ""),
            v("x2", "x of the second point", ""),
            v("y2", "y of the second point", ""),
        ],
        solutions: &[
            ("m", "(y2 - y1)/(x2 - x1)"),
            ("y2", "y1 + m*(x2 - x1)"),
            ("y1", "y2 - m*(x2 - x1)"),
        ],
        sample: &[
            ("m", 2.0),
            ("x1", 1.0),
            ("y1", 1.0),
            ("x2", 3.0),
            ("y2", 5.0),
        ],
    },
    Formula {
        id: "arc_length",
        title: "Arc length (angle in radians)",
        category: "geometry",
        equation: "s = r*th",
        vars: &[
            v("s", "arc length", "m"),
            v("r", "radius", "m"),
            v("th", "angle in radians", ""),
        ],
        solutions: &[("s", "r*th"), ("r", "s/th"), ("th", "s/r")],
        sample: &[("s", 6.0), ("r", 3.0), ("th", 2.0)],
    },
    Formula {
        id: "sector_area",
        title: "Area of a circular sector (angle in radians)",
        category: "geometry",
        equation: "A = r^2*th/2",
        vars: &[
            v("A", "area", "m^2"),
            v("r", "radius", "m"),
            v("th", "angle in radians", ""),
        ],
        solutions: &[("A", "r^2*th/2"), ("r", "sqrt(2*A/th)"), ("th", "2*A/r^2")],
        sample: &[("A", 9.0), ("r", 3.0), ("th", 2.0)],
    },
    Formula {
        id: "cylinder_area",
        title: "Surface area of a cylinder",
        category: "geometry",
        equation: "A = 2*pi*r*(r + h)",
        vars: &[
            v("A", "surface area", "m^2"),
            v("r", "radius", "m"),
            v("h", "height", "m"),
        ],
        solutions: &[("A", "2*pi*r*(r + h)"), ("h", "A/(2*pi*r) - r")],
        sample: &[("A", 87.96459430051421), ("r", 2.0), ("h", 5.0)],
    },
];

/// Formulas the user defined in `definitions.toml`. Leaked for the life of the program, like
/// user units, because a `Formula` is borrowed for `'static` while a calculation runs.
static USER_FORMULAS: RwLock<Vec<&'static Formula>> = RwLock::new(Vec::new());

/// Every formula: the built-in library, then the user's.
pub fn all() -> Vec<&'static Formula> {
    let mut out: Vec<&'static Formula> = FORMULAS.iter().collect();
    out.extend(user_formulas());
    out
}

pub fn user_formulas() -> Vec<&'static Formula> {
    USER_FORMULAS.read().map(|f| f.clone()).unwrap_or_default()
}

pub fn find(name: &str) -> Option<&'static Formula> {
    FORMULAS.iter().find(|f| f.id == name).or_else(|| {
        USER_FORMULAS
            .read()
            .ok()?
            .iter()
            .copied()
            .find(|f| f.id == name)
    })
}

/// True when `unit` (such as `m/s^2`) is a unit expression Calc-Nexus can read.
pub fn is_unit_text(unit: &str) -> bool {
    matches!(
        parse(
            &format!("1 {unit}"),
            ParseOptions {
                shorthand: false,
                units: true
            }
        ),
        Ok(Expr::Qty(..))
    )
}

/// A formula written by the user, as plain text.
pub struct FormulaSpec {
    pub id: String,
    pub title: String,
    pub category: String,
    pub equation: String,
    /// `(symbol, name, unit, default)`
    pub vars: Vec<(String, String, String, Option<String>)>,
    /// `(variable, expression)` rearrangements given explicitly.
    pub solve: Vec<(String, String)>,
}

/// A polynomial written so that it can be read back: `2 * x^2 * y - 3 * x + 1`.
fn poly_text(p: &crate::engine::poly::Poly) -> String {
    use num_traits::{One, Signed};
    let mut out = String::new();
    for (monomial, coefficient) in p.terms() {
        let mut factors: Vec<String> = Vec::new();
        let magnitude = coefficient.abs();
        if !magnitude.is_one() || monomial.is_empty() {
            factors.push(format!("({magnitude})"));
        }
        for (name, power) in monomial {
            factors.push(if *power == 1 {
                name.clone()
            } else {
                format!("{name}^{power}")
            });
        }
        let term = factors.join(" * ");
        if out.is_empty() {
            if coefficient.is_negative() {
                out.push('-');
            }
        } else {
            out.push_str(if coefficient.is_negative() {
                " - "
            } else {
                " + "
            });
        }
        out.push_str(&term);
    }
    if out.is_empty() {
        out.push('0');
    }
    out
}

fn leak(text: &str) -> &'static str {
    Box::leak(text.to_string().into_boxed_str())
}

/// Checks a user formula and adds it. Rearrangements the user did not give are derived when the
/// equation is a polynomial that is linear in the variable.
pub fn define_formula(spec: &FormulaSpec) -> Result<&'static Formula, String> {
    let valid_id = |t: &str| {
        !t.is_empty()
            && t.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && t.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    if !valid_id(&spec.id) {
        return Err(format!(
            "formula id `{}` must be lowercase letters, digits and `_`, starting with a letter",
            spec.id
        ));
    }
    if crate::mode::is_function_name(&spec.id) || crate::mode::required_mode(&spec.id).is_some() {
        return Err(format!(
            "`{}` is already a function, command or formula",
            spec.id
        ));
    }
    let id = &spec.id;
    let plain = ParseOptions {
        shorthand: true,
        units: false,
    };
    let equation = parse(&spec.equation, plain)
        .map_err(|e| format!("{id}: the equation is not valid ({e})"))?;
    let Expr::Eq(lhs, rhs) = &equation else {
        return Err(format!(
            "{id}: the equation needs an `=`, for example F = m*a"
        ));
    };
    if spec.vars.len() < 2 {
        return Err(format!("{id}: list at least two variables"));
    }
    let mut vars = Vec::new();
    for (symbol, name, unit, default) in &spec.vars {
        let ok = symbol
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && symbol
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok
            || crate::mode::is_function_name(symbol)
            || vars.iter().any(|v: &Var| v.symbol == symbol)
        {
            return Err(format!(
                "{id}: `{symbol}` cannot be used as a variable name (letters and digits, not a function, not repeated)"
            ));
        }
        if !unit.is_empty() && !is_unit_text(unit) {
            return Err(format!(
                "{id}: cannot read the unit `{unit}` for {symbol} (write units like m/s^2 or kg*m/s^2, without parentheses)"
            ));
        }
        if let Some(d) = default {
            let parsed = parse(
                d,
                ParseOptions {
                    shorthand: false,
                    units: true,
                },
            );
            if parsed.is_err() {
                return Err(format!("{id}: the default `{d}` for {symbol} is not valid"));
            }
        }
        vars.push(Var {
            symbol: leak(symbol),
            name: leak(if name.is_empty() { symbol } else { name }),
            unit: leak(unit),
            default: default.as_deref().map(leak),
        });
    }
    let mut used = equation.names();
    used.retain(|n| !crate::mode::is_constant(n));
    if let Some(unknown) = used.iter().find(|n| !vars.iter().any(|v| v.symbol == **n)) {
        return Err(format!(
            "{id}: `{unknown}` appears in the equation but is not listed in vars"
        ));
    }

    // Rearrangements: the user's own, then derived ones for variables not covered.
    let mut solutions: Vec<(String, String)> = Vec::new();
    for (symbol, text) in &spec.solve {
        if !vars.iter().any(|v| v.symbol == symbol) {
            return Err(format!(
                "{id}: solve names `{symbol}`, which is not a variable"
            ));
        }
        if parse(text, plain).is_err() {
            return Err(format!("{id}: the expression for {symbol} is not valid"));
        }
        solutions.push((symbol.clone(), text.clone()));
    }
    let difference = crate::engine::poly::Poly::from_expr(&Expr::minus(
        Expr::group((**lhs).clone()),
        Expr::group((**rhs).clone()),
    ));
    for var in &vars {
        if solutions.iter().any(|(s, _)| s == var.symbol) {
            continue;
        }
        if let Some(p) = &difference
            && p.degree_in(var.symbol) == 1
        {
            let (c0, c1) = (p.coeff_in(var.symbol, 0), p.coeff_in(var.symbol, 1));
            let text = format!("-({})/({})", poly_text(&c0), poly_text(&c1));
            solutions.push((var.symbol.to_string(), text));
        }
    }
    if solutions.is_empty() {
        return Err(format!(
            "{id}: no variable can be solved for; give rearrangements in a [formula.solve] table"
        ));
    }
    let solutions: Vec<(&'static str, &'static str)> =
        solutions.iter().map(|(s, e)| (leak(s), leak(e))).collect();
    let formula: &'static Formula = Box::leak(Box::new(Formula {
        id: leak(id),
        title: leak(if spec.title.is_empty() {
            id
        } else {
            &spec.title
        }),
        category: leak(&spec.category),
        equation: leak(&spec.equation),
        vars: Box::leak(vars.into_boxed_slice()),
        solutions: Box::leak(solutions.into_boxed_slice()),
        sample: &[],
    }));
    USER_FORMULAS
        .write()
        .map_err(|_| "the formula table is unavailable".to_string())?
        .push(formula);
    Ok(formula)
}

impl Formula {
    fn var(&self, symbol: &str) -> Option<&Var> {
        self.vars.iter().find(|v| v.symbol == symbol)
    }

    fn solution_for(&self, symbol: &str) -> Option<&'static str> {
        self.solutions
            .iter()
            .find(|(s, _)| *s == symbol)
            .map(|(_, e)| *e)
    }
}

fn parse_text(text: &str) -> Expr {
    parse(
        text,
        ParseOptions {
            shorthand: true,
            units: false,
        },
    )
    .expect("formula table text parses")
}

/// The expected unit of a variable (`None` for plain numbers).
fn expected_unit(var: &Var) -> Option<Unit> {
    if var.unit.is_empty() {
        return None;
    }
    let Ok(Expr::Qty(_, unit)) = parse(
        &format!("1 {}", var.unit),
        ParseOptions {
            shorthand: false,
            units: true,
        },
    ) else {
        panic!("unit `{}` in the formula table parses", var.unit);
    };
    Some(unit)
}

/// The value of a given expression, with its units.
fn evaluate_given(e: &Expr, env: &Env) -> Result<Value, EvalError> {
    match reduce_arithmetic(e, env)?.answer {
        Answer::Value(v) => Ok(v),
        Answer::Symbolic { approx, .. } => Ok(Value::approx(approx)),
        _ => Err(EvalError::Invalid(
            "a given value must be a number, optionally with units".into(),
        )),
    }
}

/// Values written without names fill the formula's variables in the order `/ref <name>` shows
/// them, skipping the first (the result) and any with a default: `circle_area(3)` is
/// `circle_area(r = 3)`, `slope(0, 0, 2, 4)` is `slope(x1 = 0, y1 = 0, x2 = 2, y2 = 4)`.
pub fn positional_variables(f: &Formula, args: &[Expr]) -> Vec<&'static str> {
    let named: Vec<&str> = args
        .iter()
        .filter_map(|a| match a {
            Expr::Eq(l, _) => match &**l {
                Expr::Ident(sym) => Some(sym.as_str()),
                _ => None,
            },
            Expr::Ident(sym) => Some(sym.as_str()),
            _ => None,
        })
        .collect();
    f.vars
        .iter()
        .skip(1)
        .filter(|v| v.default.is_none() && !named.contains(&v.symbol))
        .map(|v| v.symbol)
        .collect()
}

fn positional_to_named(f: &Formula, args: &[Expr]) -> Result<Vec<Expr>, EvalError> {
    let is_plain = |a: &Expr| {
        matches!(a, Expr::Eq(..)) || matches!(a, Expr::Ident(sym) if f.var(sym).is_some())
    };
    if args.iter().all(is_plain) {
        return Ok(args.to_vec());
    }
    let mut slots = positional_variables(f, args).into_iter();
    let mut out = Vec::new();
    for a in args {
        if is_plain(a) {
            out.push(a.clone());
        } else if let Some(sym) = slots.next() {
            out.push(Expr::Eq(
                Box::new(Expr::Ident(sym.to_string())),
                Box::new(a.clone()),
            ));
        } else {
            return Err(EvalError::Invalid(format!(
                "too many values for {}; it takes {}",
                f.id,
                positional_variables(f, &[]).join(", ")
            )));
        }
    }
    Ok(out)
}

struct Given {
    value: Value,
    shown: String,
    note: Option<String>,
}

fn qty_expr(v: &Value) -> Expr {
    Expr::from_value(v)
}

pub fn formula_command(
    f: &'static Formula,
    args: &[Expr],
    fractions: bool,
    angle: Angle,
) -> Result<Solution, EvalError> {
    formula_command_in(f, args, fractions, angle, None)
}

/// Like [`formula_command`], giving the answer in `out` (for example litres) when it has the
/// same dimension as the variable's own unit.
pub fn formula_command_in(
    f: &'static Formula,
    args: &[Expr],
    fractions: bool,
    angle: Angle,
    out: Option<&Unit>,
) -> Result<Solution, EvalError> {
    let env = Env { angle, auto: false };
    let mut givens: BTreeMap<String, Given> = BTreeMap::new();
    let mut unknown: Option<String> = None;
    let args = &positional_to_named(f, args)?;
    for a in args {
        match a {
            Expr::Eq(l, r) => {
                let Expr::Ident(sym) = &**l else {
                    return Err(EvalError::Invalid(
                        "give values as name = value, for example m = 5 kg".into(),
                    ));
                };
                if f.var(sym).is_none() {
                    return Err(EvalError::Invalid(format!(
                        "`{sym}` is not a variable of {}; its variables are {}",
                        f.id,
                        f.vars
                            .iter()
                            .map(|v| v.symbol)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )));
                }
                let value = evaluate_given(r, &env)?;
                givens.insert(
                    sym.clone(),
                    Given {
                        value,
                        shown: expr_text(r, fractions),
                        note: None,
                    },
                );
            }
            Expr::Ident(sym) if f.var(sym).is_some() => unknown = Some(sym.clone()),
            other => {
                return Err(EvalError::Invalid(format!(
                    "unexpected argument `{}`; give values as name = value",
                    expr_text(other, fractions)
                )));
            }
        }
    }
    // Defaults for constants that were not given.
    for var in f.vars {
        if let Some(default) = var.default
            && !givens.contains_key(var.symbol)
            && unknown.as_deref() != Some(var.symbol)
        {
            let e = parse(
                default,
                ParseOptions {
                    shorthand: false,
                    units: true,
                },
            )
            .expect("default parses");
            let value = evaluate_given(&e, &env)?;
            givens.insert(
                var.symbol.to_string(),
                Given {
                    value,
                    shown: default.to_string(),
                    note: Some(format!("default {}", var.name)),
                },
            );
        }
    }
    let missing: Vec<&str> = f
        .vars
        .iter()
        .map(|v| v.symbol)
        .filter(|s| !givens.contains_key(*s))
        .collect();
    let unknown = match (unknown, missing.as_slice()) {
        (Some(u), _) => {
            givens.remove(&u);
            u
        }
        (None, [only]) => (*only).to_string(),
        (None, []) => {
            return Err(EvalError::Invalid(
                "every variable has a value; leave out the one you want to find".into(),
            ));
        }
        (None, many) => {
            return Err(EvalError::Invalid(format!(
                "give a value for every variable except the one to find; missing: {}",
                many.join(", ")
            )));
        }
    };
    if let Some(extra) = f
        .vars
        .iter()
        .map(|v| v.symbol)
        .find(|s| *s != unknown && !givens.contains_key(*s))
    {
        return Err(EvalError::Invalid(format!(
            "a value for {extra} is needed to find {unknown}"
        )));
    }
    let solution_text = f.solution_for(&unknown).ok_or_else(|| {
        EvalError::Unsupported(format!(
            "{} cannot be found from {} with a closed-form rearrangement here; it can be solved for: {}",
            unknown,
            f.id,
            f.solutions.iter().map(|(s, _)| *s).collect::<Vec<_>>().join(", ")
        ))
    })?;

    // Units: check dimensions, assume SI for bare numbers (and say so).
    let geometry_unitless =
        f.category == "geometry" && givens.values().all(|g| g.value.unit.is_none());
    for var in f.vars {
        let Some(given) = givens.get_mut(var.symbol) else {
            continue;
        };
        let Some(expected) = expected_unit(var) else {
            continue;
        };
        match &given.value.unit {
            Some(u) if u.dim() != expected.dim() => {
                return Err(EvalError::IncompatibleUnits(format!(
                    "{} ({}) must be a {} (like {}), but {} is a {}",
                    var.symbol,
                    var.name,
                    dim_name(&expected.dim()),
                    var.unit,
                    given.shown,
                    dim_name(&u.dim())
                )));
            }
            Some(_) => {}
            None if geometry_unitless => {}
            None if f.category == "geometry" => {
                return Err(EvalError::IncompatibleUnits(format!(
                    "{} has no unit while other values do; give units on every length so the working stays consistent",
                    var.symbol
                )));
            }
            None => {
                given.value.unit = Some(expected);
                given.note = Some(format!("no unit given; assumed {}", var.unit));
            }
        }
    }

    let solution_expr = parse_text(solution_text);
    let (var_name, var_unit) = f
        .var(&unknown)
        .map(|v| (v.name, expected_unit(v)))
        .expect("unknown is a variable");

    let mut steps = Vec::new();
    steps.push(Step::section(
        "Formula",
        Item::Text(format!(
            "{}   ({})",
            f.equation.replace('*', " * "),
            f.title
        )),
    ));
    let mut lines = Vec::new();
    for var in f.vars {
        if let Some(g) = givens.get(var.symbol) {
            let note = g
                .note
                .as_ref()
                .map(|n| format!("   ({n})"))
                .unwrap_or_default();
            lines.push(format!(
                "{} = {}{note}   [{}]",
                var.symbol,
                expr_text(&qty_text(&g.value), fractions),
                var.name
            ));
        }
    }
    steps.push(Step::section("Givens", Item::Text(lines.join("\n"))));
    steps.push(Step::section(
        "Find",
        Item::Text(format!(
            "{unknown}   [{var_name}{}]",
            var_unit
                .as_ref()
                .map(|u| format!(", in {}", u.display(false)))
                .unwrap_or_default()
        )),
    ));
    let isolated = f.equation.split('=').next().map(str::trim) == Some(unknown.as_str());
    steps.push(Step::note(
        Item::Equation(Expr::var(&unknown), solution_expr.clone()),
        if isolated {
            format!("The formula already gives {unknown}")
        } else {
            format!("Rearrange the formula to solve for {unknown}")
        },
    ));
    // Substitute.
    let mut substituted = solution_expr.clone();
    for var in f.vars {
        if let Some(g) = givens.get(var.symbol) {
            substituted = substituted.substitute(var.symbol, &qty_expr(&g.value));
        }
    }
    let label = Expr::var(&unknown);
    steps.push(Step::note(
        Item::Equation(label.clone(), substituted.clone()),
        "Substitute the given values (with their units)",
    ));
    let reduced = reduce_arithmetic(&substituted, &env)?;
    push_reduction(
        &mut steps,
        &label,
        &substituted,
        reduced.steps.clone(),
        fractions,
    );

    // The answer, expressed in the variable's own unit (for example J, not kg*km^2/h^2).
    let mut result_value = match &reduced.answer {
        Answer::Value(v) => v.clone(),
        Answer::Symbolic { approx, .. } => Value::approx(*approx),
        _ => {
            return Err(EvalError::Invalid(
                "the formula did not produce a number".into(),
            ));
        }
    };
    if let (Some(have), Some(want)) = (&result_value.unit, &var_unit)
        && have != want
        && have.dim() == want.dim()
    {
        let converted = super::arithmetic::convert_value(&result_value, want)?;
        steps.push(Step {
            item: Item::Equation(label.clone(), Expr::from_value(&converted)),
            op: Op::Convert {
                from: result_value.clone(),
                to: converted.clone(),
            },
        });
        result_value = converted;
    }
    // With no `to <unit>`, answer in the unit the user already used for that kind of quantity.
    let preferred: Option<Unit> = match (out, &result_value.unit) {
        (None, Some(have)) => givens
            .values()
            .filter_map(|g| g.value.unit.clone())
            .find(|u| u.dim() == have.dim() && u != have && !u.is_offset_scale()),
        _ => None,
    };
    let out = out.or(preferred.as_ref());
    if let (Some(target), Some(have)) = (out, &result_value.unit) {
        if have.dim() != target.dim() {
            return Err(EvalError::IncompatibleUnits(format!(
                "{unknown} is a {}, so it cannot be shown in {}",
                dim_name(&have.dim()),
                target.display(false)
            )));
        }
        if have != target {
            let converted = super::arithmetic::convert_value(&result_value, target)?;
            steps.push(Step {
                item: Item::Equation(label.clone(), Expr::from_value(&converted)),
                op: Op::Convert {
                    from: result_value.clone(),
                    to: converted.clone(),
                },
            });
            result_value = converted;
        }
    }
    let mut items = Vec::new();
    match (&reduced.answer, &reduced.exact_form) {
        _ if result_value.is_exact() && is_short(&result_value) => items.push(Item::Equation(
            label.clone(),
            Expr::from_value(&result_value),
        )),
        _ if result_value.is_exact() => items.push(Item::Approx {
            label: Some(unknown.clone()),
            value: result_value.scalar.to_f64(),
            unit: result_value.unit.clone(),
        }),
        (_, exact) => {
            if let Some(exact) = exact {
                match pi_coefficient(exact, result_value.scalar.to_f64()) {
                    Some(text) => {
                        let unit = result_value
                            .unit
                            .as_ref()
                            .map(|u| format!(" {}", u.display(false)))
                            .unwrap_or_default();
                        items.push(Item::Text(format!(
                            "{} = {text}{unit}",
                            expr_text(&label, fractions)
                        )));
                    }
                    None => items.push(Item::Equation(label.clone(), exact.clone())),
                }
            }
            items.push(Item::Approx {
                label: Some(unknown.clone()),
                value: result_value.scalar.to_f64(),
                unit: result_value.unit.clone(),
            });
        }
    }

    // Verification: dimensions, then substitute everything into the original equation.
    let mut checks = Vec::new();
    if let (Some(u), Some(expected)) = (&result_value.unit, &var_unit) {
        checks.push(if u.dim() == expected.dim() {
            Verification::Verified(format!(
                "the result has the dimension of {}",
                dim_name(&expected.dim())
            ))
        } else {
            Verification::Failed(format!(
                "the result has the dimension of {}, expected {}",
                dim_name(&u.dim()),
                dim_name(&expected.dim())
            ))
        });
    }
    checks.push(check_equation(f, &givens, &unknown, &result_value, &env));
    let verification = combine(checks);

    let mut s = steps_solution(
        &format!("{} ({})", f.title, f.id),
        Item::Text(format!(
            "{}\n{}",
            f.equation.replace('*', " * "),
            args.iter()
                .map(|a| expr_text(a, fractions))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        steps,
        Answer::Items(items),
        verification,
        fractions,
    );
    if f.category == "geometry" && geometry_unitless {
        s.notices
            .push("No units were given, so the result is a plain number.".into());
    }
    Ok(s)
}

/// `9π` or `32π/3` for a result that is a small rational multiple of pi (and nothing else).
fn pi_coefficient(exact: &Expr, approx: f64) -> Option<String> {
    if exact.names() != ["pi"] || !approx.is_finite() {
        return None;
    }
    let ratio = approx / std::f64::consts::PI;
    for d in 1..=60i64 {
        let n = (ratio * d as f64).round();
        if n != 0.0 && (ratio - n / d as f64).abs() < 1e-12 * ratio.abs().max(1.0) {
            let n = n as i64;
            let g = gcd_i64(n.abs(), d);
            let (n, d) = (n / g, d / g);
            let top = match n {
                1 => "π".to_string(),
                -1 => "-π".to_string(),
                _ => format!("{n}π"),
            };
            return Some(if d == 1 { top } else { format!("{top}/{d}") });
        }
    }
    None
}

fn gcd_i64(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd_i64(b, a % b) }
}

/// True when an exact value is short enough to read (`3/8`, `250`) rather than a long fraction.
fn is_short(v: &Value) -> bool {
    match &v.scalar {
        Scalar::Exact(r) => r.numer().to_string().len() + r.denom().to_string().len() <= 16,
        Scalar::Approx(_) => true,
    }
}

fn qty_text(v: &Value) -> Expr {
    Expr::from_value(v)
}

/// Puts every value, including the result, into the original equation and compares the sides.
fn check_equation(
    f: &Formula,
    givens: &BTreeMap<String, Given>,
    unknown: &str,
    result: &Value,
    env: &Env,
) -> Verification {
    let Some((l, r)) = f.equation.split_once('=') else {
        return Verification::Unverified("formula has no equation".into());
    };
    let mut values: BTreeMap<String, Value> = givens
        .iter()
        .map(|(k, g)| (k.clone(), g.value.clone()))
        .collect();
    values.insert(unknown.to_string(), result.clone());
    let eval = |text: &str| -> Option<Value> {
        let mut e = parse_text(text);
        for (name, v) in &values {
            e = e.substitute(name, &qty_expr(v));
        }
        match reduce_arithmetic(&e, env).ok()?.answer {
            Answer::Value(v) => Some(v),
            Answer::Symbolic { approx, .. } => Some(Value::approx(approx)),
            _ => None,
        }
    };
    let (Some(a), Some(b)) = (eval(l), eval(r)) else {
        return Verification::Unverified(
            "the original equation could not be evaluated with these values".into(),
        );
    };
    let dims_equal = a.unit.as_ref().map(Unit::dim) == b.unit.as_ref().map(Unit::dim)
        || (a.unit.is_none() && b.unit.is_none());
    if !dims_equal {
        return Verification::Failed(
            "the two sides of the equation have different dimensions".into(),
        );
    }
    let si = |v: &Value| match (&v.scalar, &v.unit) {
        (Scalar::Exact(x), Some(u)) => Some(crate::value::ratio_to_f64(&(x * u.factor()))),
        (s, Some(u)) => Some(s.to_f64() * crate::value::ratio_to_f64(&u.factor())),
        (s, None) => Some(s.to_f64()),
    };
    let exact_equal = match (&a.scalar, &b.scalar, &a.unit, &b.unit) {
        (Scalar::Exact(x), Scalar::Exact(y), ua, ub) => {
            let fa = ua.as_ref().map_or_else(
                || num_rational::BigRational::from_integer(1.into()),
                Unit::factor,
            );
            let fb = ub.as_ref().map_or_else(
                || num_rational::BigRational::from_integer(1.into()),
                Unit::factor,
            );
            Some(x * fa == y * fb)
        }
        _ => None,
    };
    match exact_equal {
        Some(true) => Verification::Verified(format!(
            "substituting every value into {} gives equal sides",
            f.equation
        )),
        Some(false) => Verification::Failed("the two sides of the original equation differ".into()),
        None => match (si(&a), si(&b)) {
            (Some(x), Some(y)) if close(x, y) => Verification::ApproximatelyChecked(format!(
                "both sides of {} agree numerically",
                f.equation
            )),
            (Some(x), Some(y)) => Verification::Failed(format!("the two sides differ: {x} vs {y}")),
            _ => Verification::Unverified("the sides could not be compared".into()),
        },
    }
}

/// `formula(name)`: describes a formula.
pub fn describe(f: &'static Formula) -> Solution {
    let mut lines = vec![format!(
        "{}   ({})",
        f.equation.replace('*', " * "),
        f.title
    )];
    for v in f.vars {
        let can = if f.solution_for(v.symbol).is_some() {
            "can be found"
        } else {
            "given only"
        };
        let unit = if v.unit.is_empty() {
            "plain number".to_string()
        } else {
            v.unit.to_string()
        };
        let default = v
            .default
            .map(|d| format!(", default {d}"))
            .unwrap_or_default();
        lines.push(format!(
            "{:<3} {:<30} {unit} ({can}{default})",
            v.symbol, v.name
        ));
    }
    let example = f
        .sample
        .iter()
        .skip(1)
        .map(|(s, x)| format!("{s} = {x}"))
        .collect::<Vec<_>>()
        .join(", ");
    Solution {
        layout: crate::solution::Layout::Steps,
        title: Some(format!("Formula: {}", f.id)),
        input: Item::Text(f.title.to_string()),
        fractions: true,
        steps: vec![Step::section("Variables", Item::Text(lines.join("\n")))],
        answer: Answer::Items(vec![Item::Text(format!(
            "Use it as {}(<values>); for example {}({example})",
            f.id, f.id
        ))]),
        verification: Verification::Unverified("this is a description, not a calculation".into()),
        notices: Vec::new(),
        evidence: Vec::new(),
    }
}

/// `dim(expr)`: dimensional analysis of a quantity expression.
pub fn dimension_command(arg: &Expr, fractions: bool, angle: Angle) -> Result<Solution, EvalError> {
    let env = Env { angle, auto: false };
    let reduced = reduce_arithmetic(arg, &env)?;
    let mut steps: Vec<Step> = reduced.steps.clone();
    let value = match &reduced.answer {
        Answer::Value(v) => v.clone(),
        _ => {
            return Err(EvalError::Invalid(
                "dim expects an expression with units, such as dim(5 km / 2 h)".into(),
            ));
        }
    };
    let unit = value.unit.clone().ok_or_else(|| {
        EvalError::Invalid("the expression has no units, so it is dimensionless".into())
    })?;
    let mut rows = Vec::new();
    for (def, exp) in unit.terms() {
        rows.push(format!(
            "{} (exponent {exp}) is a unit of {}",
            def.symbol(),
            dim_name(&def.dim)
        ));
    }
    steps.push(Step::note(
        Item::Text(rows.join("\n")),
        "Identify the dimension of each unit in the result",
    ));
    let dim: Dim = unit.dim();
    let base = Unit::si_base(&dim);
    steps.push(Step::note(
        Item::Text(format!("dimension = {}\nin SI base units: {}", dim_name(&dim), base.display(false))),
        "Combine the exponents of the base dimensions (L length, M mass, T time, I current, Θ temperature, N amount)",
    ));
    let verification = if base.dim() == dim {
        Verification::Verified(
            "the SI base units rebuilt from the exponents have the same dimension".into(),
        )
    } else {
        Verification::Failed("SI base units do not reproduce the dimension".into())
    };
    let mut items = vec![Item::Text(format!(
        "{} ({})",
        dim_name(&dim),
        base.display(false)
    ))];
    if let Some(named) = Unit::named_coherent(&dim) {
        items.push(Item::Text(format!(
            "the coherent SI unit is the {}",
            named.display(false)
        )));
    }
    Ok(steps_solution(
        "Dimensional analysis",
        Item::Expr(arg.clone()),
        steps,
        Answer::Items(items),
        verification,
        fractions,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(text: &str, values: &BTreeMap<&str, f64>) -> f64 {
        let e = parse_text(text);
        let vars: BTreeMap<String, f64> =
            values.iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
        crate::verify::float_eval(
            &e,
            &vars,
            &Env {
                angle: Angle::Radians,
                auto: false,
            },
        )
        .expect("evaluates")
    }

    #[test]
    fn every_rearrangement_reproduces_the_sample_values() {
        for f in FORMULAS.iter() {
            let sample: BTreeMap<&str, f64> = f.sample.iter().copied().collect();
            // The equation itself holds for the sample.
            let (l, r) = f.equation.split_once('=').expect("equation");
            let (lv, rv) = (eval(l, &sample), eval(r, &sample));
            assert!(
                close(lv, rv),
                "{}: sample violates the equation ({lv} vs {rv})",
                f.id
            );
            for (symbol, expr) in f.solutions {
                let mut others = sample.clone();
                let expected = others.remove(symbol).expect("sample has the variable");
                let got = eval(expr, &others);
                assert!(
                    close(got, expected),
                    "{}: solving for {symbol} gave {got}, expected {expected}",
                    f.id
                );
            }
            for v in f.vars {
                assert!(
                    sample.contains_key(v.symbol),
                    "{}: sample lacks {}",
                    f.id,
                    v.symbol
                );
            }
        }
    }

    #[test]
    fn units_in_the_table_parse_and_ids_are_unique() {
        let mut ids = std::collections::BTreeSet::new();
        for f in FORMULAS.iter() {
            assert!(ids.insert(f.id), "duplicate formula id {}", f.id);
            for v in f.vars {
                expected_unit(v);
                if let Some(d) = v.default {
                    parse(
                        d,
                        ParseOptions {
                            shorthand: false,
                            units: true,
                        },
                    )
                    .expect("default parses");
                }
            }
            for (_, e) in f.solutions {
                parse_text(e);
            }
        }
        assert!(find("newton2").is_some() && find("nope").is_none());
    }

    fn run(text: &str) -> Result<Solution, EvalError> {
        let e = parse(
            text,
            ParseOptions {
                shorthand: true,
                units: true,
            },
        )
        .unwrap();
        let Expr::Call { name, args } = e else {
            panic!()
        };
        formula_command(find(&name).unwrap(), &args, true, Angle::Degrees)
    }

    fn answer_line(s: &Solution) -> String {
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        match &items[0] {
            Item::Equation(l, r) => format!("{} = {}", expr_text(l, true), expr_text(r, true)),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn newton_second_law_in_every_direction() {
        let s = run("newton2(m = 5 kg, a = 2 m/s^2)").unwrap();
        assert_eq!(answer_line(&s), "F = 10 N");
        assert!(
            matches!(s.verification, Verification::Verified(_)),
            "{:?}",
            s.verification
        );
        let s = run("newton2(F = 10 N, m = 5 kg)").unwrap();
        assert_eq!(answer_line(&s), "a = 2 m/s^2");
        let s = run("newton2(F = 10 N, a = 2 m/s^2)").unwrap();
        assert_eq!(answer_line(&s), "m = 5 kg");
    }

    #[test]
    fn working_shows_formula_givens_substitution_and_units() {
        let s = run("newton2(F = 10 N, m = 5 kg)").unwrap();
        let titles: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                Op::Section(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(titles, ["Formula", "Givens", "Find"]);
        let notes: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(notes[0].contains("Rearrange"));
        assert!(notes[1].contains("Substitute"));
        let equations: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.item {
                Item::Equation(l, r) => {
                    Some(format!("{} = {}", expr_text(l, true), expr_text(r, true)))
                }
                _ => None,
            })
            .collect();
        assert!(
            equations.contains(&"a = (10 N) / (5 kg)".to_string()),
            "{equations:?}"
        );
    }

    #[test]
    fn unit_conversion_happens_inside_the_calculation() {
        let s = run("speed(d = 90 km, t = 1.5 h)").unwrap();
        assert_eq!(answer_line(&s), "v = 50/3 m/s");
        let s = run("kinetic_energy(m = 2 kg, v = 36 km/h)").unwrap();
        assert!(answer_line(&s).contains("100 J"), "{}", answer_line(&s));
        let s = run("work(F = 2 kN, d = 3 m)").unwrap();
        assert!(answer_line(&s).contains('J'), "{}", answer_line(&s));
    }

    #[test]
    fn defaults_and_assumed_units_are_stated() {
        let s = run("weight(m = 10 kg)").unwrap();
        assert!(s.steps.iter().any(|st| matches!(&st.item, Item::Text(t) if t.contains("default gravitational acceleration"))));
        let s = run("newton2(m = 5, a = 2)").unwrap();
        assert_eq!(answer_line(&s), "F = 10 N");
        assert!(
            s.steps
                .iter()
                .any(|st| matches!(&st.item, Item::Text(t) if t.contains("assumed kg")))
        );
    }

    #[test]
    fn dimension_mismatches_are_rejected_with_an_explanation() {
        let err = run("newton2(m = 5 m, a = 2 m/s^2)").unwrap_err();
        assert!(err.to_string().contains("mass"), "{err}");
        assert!(run("newton2(m = 5 kg)").is_err());
        assert!(run("newton2(m = 5 kg, a = 2 m/s^2, F = 3 N)").is_err());
        assert!(run("newton2(q = 5)").is_err());
        assert!(run("displacement(s = 10 m, u = 1 m/s, a = 2 m/s^2, t)").is_err());
    }

    #[test]
    fn geometry_with_pi_is_exact_then_approximate() {
        let s = run("circle_area(r = 3 m)").unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert_eq!(items.len(), 2);
        assert!(
            matches!(&items[1], Item::Approx { value, unit: Some(_), .. } if (value - 28.274333882308138).abs() < 1e-9)
        );
        assert!(
            matches!(s.verification, Verification::ApproximatelyChecked(_)),
            "{:?}",
            s.verification
        );
        let s = run("circle_area(r = 3)").unwrap();
        assert!(s.notices.iter().any(|n| n.contains("plain number")));
        let s = run("rectangle_area(l = 6 m, w = 4 m)").unwrap();
        assert_eq!(answer_line(&s), "A = 24 m^2");
        let s = run("pythagoras(a = 3, b = 4)").unwrap();
        assert_eq!(answer_line(&s), "c = 5");
        let s = run("heron(a = 3, b = 4, c = 5)").unwrap();
        assert_eq!(answer_line(&s), "A = 6");
        assert!(run("rectangle_area(l = 6 m, w = 4)").is_err());
    }

    #[test]
    fn electricity() {
        let s = run("ohm(V = 12 V, R = 4 ohm)").unwrap();
        assert_eq!(answer_line(&s), "I = 3 A");
        let s = run("electric_power(V = 230 V, I = 2 A)").unwrap();
        assert_eq!(answer_line(&s), "P = 460 W");
        let s = run("resistors_parallel(R1 = 4 ohm, R2 = 6 ohm)").unwrap();
        assert_eq!(answer_line(&s), "R = 12/5 ohm");
    }

    #[test]
    fn dimensional_analysis_command() {
        let e = parse(
            "dim(5 km / 2 h)",
            ParseOptions {
                shorthand: true,
                units: true,
            },
        )
        .unwrap();
        let Expr::Call { args, .. } = e else { panic!() };
        let s = dimension_command(&args[0], true, Angle::Degrees).unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert!(matches!(&items[0], Item::Text(t) if t.starts_with("velocity")));
        assert!(matches!(s.verification, Verification::Verified(_)));
        let e = parse("dim(3)", ParseOptions::default()).unwrap();
        let Expr::Call { args, .. } = e else { panic!() };
        assert!(dimension_command(&args[0], true, Angle::Degrees).is_err());
    }
}
