//! `f64::exp` and the rest must be ours, not the operating system's.
//!
//! The system's differ between versions and processors in the last digit,
//! and the island amplifies a last digit into a different week.

#![cfg(unix)]

// Nothing here names it, and an unnamed crate is not linked.
use mk_core as _;
use std::hint::black_box;

/// Inputs across each function's useful range, the same on every run.
fn inputs(low: f64, high: f64) -> impl Iterator<Item = f64> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    (0..200_000).map(move |_| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        low + (high - low) * (state >> 11) as f64 / (1u64 << 53) as f64
    })
}

fn same(name: &str, low: f64, high: f64, std: fn(f64) -> f64, ours: fn(f64) -> f64) {
    let differ = inputs(low, high)
        .filter(|&x| std(black_box(x)).to_bits() != ours(x).to_bits())
        .count();
    assert_eq!(
        differ, 0,
        "{name} is not the portable one: {differ} of 200000 differ"
    );
}

fn same2(
    name: &str,
    a: (f64, f64),
    b: (f64, f64),
    std: fn(f64, f64) -> f64,
    ours: fn(f64, f64) -> f64,
) {
    let differ = inputs(a.0, a.1)
        .zip(inputs(b.0, b.1).skip(1))
        .filter(|&(x, y)| std(black_box(x), black_box(y)).to_bits() != ours(x, y).to_bits())
        .count();
    assert_eq!(
        differ, 0,
        "{name} is not the portable one: {differ} of 200000 differ"
    );
}

#[test]
fn the_standard_library_uses_the_portable_functions() {
    same("exp", -50.0, 50.0, f64::exp, libm::exp);
    same("exp2", -50.0, 50.0, f64::exp2, libm::exp2);
    same("exp_m1", -5.0, 5.0, f64::exp_m1, libm::expm1);
    same("ln", 1e-6, 1e6, f64::ln, libm::log);
    same("ln_1p", -0.9, 10.0, f64::ln_1p, libm::log1p);
    same("log2", 1e-6, 1e6, f64::log2, libm::log2);
    same("log10", 1e-6, 1e6, f64::log10, libm::log10);
    same("sin", -100.0, 100.0, f64::sin, libm::sin);
    same("cos", -100.0, 100.0, f64::cos, libm::cos);
    same("tan", -100.0, 100.0, f64::tan, libm::tan);
    same("sin_cos.0", -100.0, 100.0, |x| x.sin_cos().0, libm::sin);
    same("sin_cos.1", -100.0, 100.0, |x| x.sin_cos().1, libm::cos);
    same("asin", -1.0, 1.0, f64::asin, libm::asin);
    same("acos", -1.0, 1.0, f64::acos, libm::acos);
    same("atan", -50.0, 50.0, f64::atan, libm::atan);
    same("sinh", -20.0, 20.0, f64::sinh, libm::sinh);
    same("cosh", -20.0, 20.0, f64::cosh, libm::cosh);
    same("tanh", -5.0, 5.0, f64::tanh, libm::tanh);
    same("cbrt", -1e6, 1e6, f64::cbrt, libm::cbrt);
    same2("powf", (1e-3, 1e3), (-5.0, 5.0), f64::powf, libm::pow);
    same2(
        "atan2",
        (-10.0, 10.0),
        (-10.0, 10.0),
        f64::atan2,
        libm::atan2,
    );
    same2("hypot", (-1e4, 1e4), (-1e4, 1e4), f64::hypot, libm::hypot);
}
