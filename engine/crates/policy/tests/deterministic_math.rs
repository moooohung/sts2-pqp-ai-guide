use sts2_policy::deterministic_math::*;
#[path="fixtures/deterministic_math_bits.rs"]
mod bits;

#[test]
fn checked_in_cross_target_bits() {
    let mismatch=bits::first_mismatch(
        |x,op|{let x=f32::from_bits(x);if op==0{expf(x).to_bits()}else{logf(x).to_bits()}},
        |x,op|{let x=f64::from_bits(x);if op==0{exp(x).to_bits()}else{log(x).to_bits()}});
    assert_eq!(mismatch,0,"checked-in target-identity fixture: differing output word {mismatch}");
}

#[test]
fn accuracy_and_ieee_edges() {
    let mut max = [0u64;4];
    let mut rng = 0x9e3779b97f4a7c15u64;
    let mut check = |x: f64, y: f32| {
        for (i,a,b) in [(0,expf(y) as f64,libm::expf(y) as f64),
            (1,logf(y) as f64,libm::logf(y) as f64),(2,exp(x),libm::exp(x)),(3,log(x),libm::log(x))] {
            if b.is_nan() { assert!(a.is_nan()); continue; }
            if !b.is_finite() { assert_eq!(a,b,"op={i} x={x:e} y={y:e}"); continue; }
            let ulp = if i<2 { (a as f32).to_bits().abs_diff((b as f32).to_bits()) as u64 }
                else { a.to_bits().abs_diff(b.to_bits()) };
            max[i] = max[i].max(ulp);
            assert!(ulp<=2,"op={i} x={x:e} y={y:e} a={a:e} b={b:e} ulp={ulp}");
        }
    };
    check(0.702102382851051,0.702102382851051f32);
    for x in [0.,-0.,f64::from_bits(1),-f64::from_bits(1),f64::MIN_POSITIVE,
        f64::MAX,-f64::MAX,f64::INFINITY,f64::NEG_INFINITY,f64::NAN,1.,-1.] { check(x,x as f32); }
    for i in 0..1_000_000u64 {
        rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17;
        check(f64::from_bits(rng),f32::from_bits(rng as u32));
        check(-746.+i as f64*(1456./999999.),-104.+i as f32*(193./999999.));
    }
    // Guarded sampler mass spans this interval; random bit patterns barely cover it.
    for i in 0..=3_000_000u64 {
        let x=0.5+i as f64/6_000_000.;
        check(x,x as f32);
    }
    for b in [0x3ff0000000000000u64,0x3ff6a09e667f3bcd,0x0010000000000000,
        709.782712893384f64.to_bits(),(-745.1332191019411f64).to_bits(),
        0.5f64.to_bits(),0.702102382851051f64.to_bits(),(0.5f64.sqrt()).to_bits()] {
        for d in -32..=32 { let x=f64::from_bits(b.wrapping_add_signed(d));check(x,x as f32); }
    }
    assert_eq!(log(1.).to_bits(),0);
    assert_eq!(exp(-0.).to_bits(),1f64.to_bits());
    eprintln!("deterministic_math max ulp [expf,logf,exp,log]={max:?}");
}
