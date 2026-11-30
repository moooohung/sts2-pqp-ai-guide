//! Target-independent policy exp/log. IEEE round-to-nearest arithmetic only: no
//! `mul_add`, platform transcendental, or fast-math/reassociation flags.
//! NaNs are canonicalized, including negative log arguments. Signed zero,
//! infinities and gradual underflow follow exp/log's usual real-domain limits.
//!
//! # Accuracy contract
//!
//! Each of `expf`, `logf`, `exp`, `log` is at most **2 adjacent representable
//! values from libm 0.2.16**, not necessarily bit-identical to it. The `expf`,
//! `exp` and `logf` budgets below are derived; the `log` budget rests on the
//! two-word arithmetic bound stated there, which is assumed rather than proved
//! here and is supported by dense tests (every f64 sample checked so far is
//! within 1 ulp of libm). It assumes
//! IEEE binary32/binary64, round-to-nearest/ties-even, gradual underflow, and the
//! unfused evaluation order written here. Zeros/infinities use their limiting
//! values; NaNs (also negative log arguments) use fixed positive quiet-NaN bits.
//!
//! ## Error budget
//!
//! Write u=2^-53, R=.347, E=exp(R), L=exp(-R). The reduction has |r|<R:
//! n*LN2_HI is exact (32 significant bits times an integer |n|<=1076).
//! |LN2_HI+LN2_LO-ln(2)|<2^-85; the rounded n*LN2_LO and that split contribute
//! <5e-7*u to the reduced argument. `exp` retains the subtraction residual.
//!
//! * `expf`: degree 7's relative Taylor remainder is bounded by
//!   E^2*R^8/8! < 1.044e-8. Binary64 reduction/evaluation adds <16*u.
//!   Including the binary32 rounding gives <.68 ulp of the exact value.
//! * `exp`: evaluate 1+(r+(r*r*P2(r)+residual)), not 1+r*(1+r*P2).
//!   Let Q=L-1+R. Horner roundoff, rounded coefficients, the two products,
//!   and the final additions contribute at most
//!   [1+(E-1)+2*Q/L+(E-1-R)/L+(E-1-R-R^2/2)/L]*u <1.674*u.
//!   Adding the residual costs at most [Q/L+R*(E-1)]*u <.221*u
//!   (the second term bounds the omitted derivative correction).
//!   Degree 14's remainder E^2*R^15/15! <.001756*u, reduction <5e-7*u,
//!   and higher-order rounding terms <1e-9*u: total relative error <1.90*u.
//!   Power-of-two scaling is exact for normal results. At subnormals this is
//!   <.95 of the minimum quantum before the final <=.5-quantum rounding.
//! * `log`: x=2^e*m, m in [1/sqrt(2),sqrt(2)] up to endpoint rounding;
//!   z=(m-1)/(m+1) still satisfies |z|<.172.
//!   Evaluate the degree-21 odd atanh series with two-word arithmetic.
//!   Its relative remainder is <=.172^22/[23*(1-.172^2)] <.00614*u.
//!   Rounded coefficients contribute <=.172^2/[3*(1-.172^2)]*u <.01017*u.
//!   Two-sum/Dekker-product transforms are exact before low-word rounding.
//!   Assumed (not derived here): normalized two-word add/multiply/divide
//!   errors are <=64*u^2 in operand magnitudes. There are <1024 arithmetic operations; reconstruction has
//!   (|e*ln(2)|+|log(m)|)/|log(x)|<4 (or e=0, with no cancellation).
//!   Thus even a 2^20*u^2 relative budget covers their accumulated roundoff.
//!   The ln(2) split contributes <1e-9*u relative. Rounding to one word
//!   therefore gives <.52 ulp of exact log. Underflow of a low series term
//!   adds <1024*2^-1074 absolute; |nonzero log(x)|>=2^-54, so it is negligible.
//! * `logf`: the preceding binary64 error is <2^-28 binary32 ulp before
//!   the final binary32 rounding (including its possible double rounding).
//!
//! Libm's exp/log reference algorithms bound their error by <1 ulp. The above
//! budgets thus give distance <=2 from that reference. At binade boundaries
//! the exp polynomial is 1+r+O(r^2); that the adjacent-value bound also holds
//! across the spacing change is checked by tests, not proved here.
//! Zero/subnormal outputs use the minimum quantum.
//! The checked-in bit fixture tests target identity separately from accuracy.
const LN2_HI: f64 = 0.6931471803691238;
const LN2_LO: f64 = 1.9082149292705877e-10;
const NAN: f64 = f64::from_bits(0x7ff8_0000_0000_0000);

#[inline]
fn reduce(x: f64) -> (i32, f64, f64) {
    let n = (x * std::f64::consts::LOG2_E + if x < 0. { -0.5 } else { 0.5 }) as i32;
    (n, x - n as f64 * LN2_HI, n as f64 * LN2_LO)
}

#[inline]
fn power(n: i32) -> f64 {
    f64::from_bits(((n + 1023) as u64) << 52)
}

/// Distance <=2 binary32 ulp from libm; see the module's error budget.
#[inline]
pub fn expf(x: f32) -> f32 {
    if x.is_nan() { return f32::from_bits(0x7fc0_0000); }
    if x > 89. { return f32::INFINITY; }
    if x < -104. { return 0.; }
    let (n, hi, lo) = reduce(x as f64);
    let r = hi-lo;
    let p = 1. + r * (1. + r * (1./2. + r * (1./6. + r * (1./24. +
        r * (1./120. + r * (1./720. + r * (1./5040.)))))));
    (p * power(n)) as f32
}

/// Distance <=2 binary64 ulp from libm; compensated degree-14 exponential.
#[inline]
pub fn exp(x: f64) -> f64 {
    if x.is_nan() { return NAN; }
    if x > 710. { return f64::INFINITY; }
    if x < -746. { return 0.; }
    let (n, hi, lo) = reduce(x);
    let reduced = two_sum(hi,-lo);
    let r = reduced.hi;
    let mut p = 1./87178291200.;
    p = 1./6227020800. + r*p;
    p = 1./479001600. + r*p;
    p = 1./39916800. + r*p;
    p = 1./3628800. + r*p;
    p = 1./362880. + r*p;
    p = 1./40320. + r*p;
    p = 1./5040. + r*p;
    p = 1./720. + r*p;
    p = 1./120. + r*p;
    p = 1./24. + r*p;
    p = 1./6. + r*p;
    p = 1./2. + r*p;
    let y = 1. + (r + (r*r*p + reduced.lo));
    if n > 1023 { (y * power(n-1023)) * power(1023) }
    else if n < -1022 { (y * power(n+1074)) * f64::from_bits(1) }
    else { y * power(n) }
}

/// Distance <=2 binary32 ulp from libm; NaN bits do not depend on a float cast.
#[inline]
pub fn logf(x: f32) -> f32 {
    if x < 0. || x.is_nan() { return f32::from_bits(0x7fc0_0000); }
    log(x as f64) as f32
}

// These transforms see only reduced log operands (or a reduced exp argument),
// so splitting cannot overflow. Tiny low products may underflow; see the budget.
#[derive(Clone,Copy)]
struct Extended { hi:f64, lo:f64 }
#[inline]
fn two_sum(a:f64,b:f64)->Extended {
    let hi=a+b;
    let v=hi-a;
    Extended{hi,lo:(a-(hi-v))+(b-v)}
}
#[inline]
fn product(a:f64,b:f64)->Extended {
    let hi=a*b;
    let ca=134217729.*a; let cb=134217729.*b;
    let ah=ca-(ca-a); let bh=cb-(cb-b);
    let al=a-ah; let bl=b-bh;
    Extended{hi,lo:((ah*bh-hi)+ah*bl+al*bh)+al*bl}
}
impl Extended {
    #[inline]
    fn from(hi:f64)->Self { Self{hi,lo:0.} }
    #[inline]
    fn add(self,b:Self)->Self {
        let s=two_sum(self.hi,b.hi);
        two_sum(s.hi,(s.lo+self.lo)+b.lo)
    }
    #[inline]
    fn mul(self,b:Self)->Self {
        let p=product(self.hi,b.hi);
        two_sum(p.hi,p.lo+(self.hi*b.lo+self.lo*b.hi))
    }
    #[inline]
    fn ratio(n:f64,d:Self)->Self {
        let q=n/d.hi;
        let residual=Self::from(n).add(d.mul(Self::from(-q)));
        two_sum(q,(residual.hi+residual.lo)/d.hi)
    }
}

/// Distance <=2 binary64 ulp from libm, including probability mass in [0.5,1].
/// Two-word division/series evaluation avoids the rounded `2*z*p` error.
#[inline]
pub fn log(mut x: f64) -> f64 {
    if x == 0. { return f64::NEG_INFINITY; }
    if x < 0. || x.is_nan() { return NAN; }
    if x == f64::INFINITY { return x; }
    if x == 1. { return 0.; }
    let mut e = 0;
    if x < f64::MIN_POSITIVE { x *= 18014398509481984.; e -= 54; }
    let bits = x.to_bits();
    e += ((bits >> 52) as i32) - 1023;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | (1023u64 << 52));
    if m > std::f64::consts::SQRT_2 { m *= 0.5; e += 1; }
    let f=m-1.; // Exact by Sterbenz's lemma.
    let z=Extended::ratio(f,two_sum(2.,f));
    let s=z.mul(z);
    let mut p=Extended::from(1./21.);
    for denominator in [19.,17.,15.,13.,11.,9.,7.,5.,3.] {
        p=Extended::from(1./denominator).add(s.mul(p));
    }
    let atanh=z.mul(Extended::from(1.).add(s.mul(p)));
    let reduced=Extended{hi:2.*atanh.hi,lo:2.*atanh.lo};
    let result=Extended::from(e as f64*LN2_HI).add(product(e as f64,LN2_LO)).add(reduced);
    result.hi
}

