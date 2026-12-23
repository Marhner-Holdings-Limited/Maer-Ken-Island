//! The simulation's own `exp`, `sin`, `pow` and the rest.
//!
//! `f64::exp` calls whatever C maths library the machine has, and those
//! disagree in the last digit between versions and between processors. An
//! island turns a last digit into a different week, so the same seed gave
//! one digest on one Linux and another on the next.
//!
//! These definitions carry the C names, so every program that links this
//! crate uses them in place of the system's: our code, the imported human
//! runtime and third-party crates alike, with no call site changed.
//! `tests/portable_math.rs` checks that it took effect and
//! `scripts/check-portable-math.sh` that a built binary imports none.
//!
//! Only functions whose result is not exactly defined are here. `sqrt`,
//! `floor`, `fmod` and `fma` have one right answer everywhere.
//!
//! Unix only: elsewhere the C library may refuse a second definition, so
//! digests there are that system's own.

macro_rules! portable {
    ($($name:ident($($arg:ident),+);)+) => {$(
        #[no_mangle]
        extern "C" fn $name($($arg: f64),+) -> f64 {
            libm::$name($($arg),+)
        }
    )+

        /// Kept through link-time optimisation, which can otherwise drop
        /// these before it turns `f64::exp` into a call to `exp`.
        #[used]
        static KEEP: Functions = Functions(&[$($name as *const ()),+, sincos as *const ()]);
    };
}

struct Functions(#[allow(dead_code)] &'static [*const ()]);
// SAFETY: addresses of functions, never read or written through.
unsafe impl Sync for Functions {}

portable! {
    exp(x);
    exp2(x);
    expm1(x);
    log(x);
    log1p(x);
    log2(x);
    log10(x);
    sin(x);
    cos(x);
    tan(x);
    asin(x);
    acos(x);
    atan(x);
    sinh(x);
    cosh(x);
    tanh(x);
    cbrt(x);
    pow(x, y);
    atan2(x, y);
    hypot(x, y);
}

/// The compiler merges a `sin` and a `cos` of one angle into this, or does
/// not, depending on optimisation; both ways must agree.
///
/// # Safety
/// `s` and `c` must be valid for writing an `f64`, as in C.
#[no_mangle]
unsafe extern "C" fn sincos(x: f64, s: *mut f64, c: *mut f64) {
    // SAFETY: the caller's contract.
    unsafe {
        s.write(libm::sin(x));
        c.write(libm::cos(x));
    }
}
