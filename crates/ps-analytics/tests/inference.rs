//! Statistical building blocks: known values, invariants, and the shared test
//! vectors the website checks its own aggregation against
//! (`tests/vectors/inference.json`, regenerated with `UPDATE_VECTORS=1`).

use glam::{Quat, Vec3};
use ps_analytics::inference::*;
use serde_json::{Value, json};
use std::path::Path;

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn wilson_known_values() {
    // Reference values (Newcombe 1998, method 3): 8/10 → [0.4902, 0.9433].
    let i = wilson(8.0, 10.0, Z95).unwrap();
    assert!(
        close(i.lo, 0.4902, 5e-4) && close(i.hi, 0.9433, 5e-4),
        "{i:?}"
    );
    // 0/10 → [0, 0.2775]; 10/10 → [0.7225, 1].
    let z = wilson(0.0, 10.0, Z95).unwrap();
    assert!(z.lo == 0.0 && close(z.hi, 0.2775, 5e-4), "{z:?}");
    let o = wilson(10.0, 10.0, Z95).unwrap();
    assert!(
        close(o.lo, 0.7225, 5e-4) && close(o.hi, 1.0, 1e-12),
        "{o:?}"
    );
    assert!(wilson(1.0, 0.0, Z95).is_none());
    assert!(wilson(11.0, 10.0, Z95).is_none());
}

#[test]
fn wilson_narrows_with_sample_and_contains_estimate() {
    let mut last = 1.0;
    for n in [10.0, 100.0, 1000.0, 10000.0] {
        let i = wilson(0.3 * n, n, Z95).unwrap();
        assert!(i.lo <= 0.3 && 0.3 <= i.hi);
        assert!(i.hi - i.lo < last);
        last = i.hi - i.lo;
    }
}

#[test]
fn small_samples_do_not_beat_large_ones() {
    // 2/2 must not look better than 180/300 once uncertainty is accounted for:
    // its lower bound is below.
    let small = wilson(2.0, 2.0, Z95).unwrap();
    let large = wilson(180.0, 300.0, Z95).unwrap();
    assert!(small.lo < large.lo, "{small:?} vs {large:?}");
}

#[test]
fn cluster_ratio_basics() {
    // Identical clusters: zero variance, interval collapses on the ratio.
    let (r, i) = cluster_ratio(&[(10.0, 20.0), (5.0, 10.0), (20.0, 40.0)], Z95, None).unwrap();
    assert!(close(r, 0.5, 1e-12) && close(i.lo, 0.5, 1e-12) && close(i.hi, 0.5, 1e-12));
    // Ratio of sums, not mean of ratios: (1 + 30) / (2 + 100).
    let (r, i) = cluster_ratio(&[(1.0, 2.0), (30.0, 100.0)], Z95, Some((0.0, 1.0))).unwrap();
    assert!(close(r, 31.0 / 102.0, 1e-12));
    assert!(i.lo <= r && r <= i.hi && i.lo >= 0.0 && i.hi <= 1.0);
    // One cluster, or no denominator: no interval.
    assert!(cluster_ratio(&[(3.0, 10.0)], Z95, None).is_none());
    assert!(cluster_ratio(&[(3.0, 0.0), (1.0, 0.0)], Z95, None).is_none());
}

#[test]
fn cluster_ratio_is_invariant_to_cluster_order_and_scale() {
    let a = [(3.0, 10.0), (7.0, 12.0), (1.0, 9.0), (5.0, 5.0)];
    let mut b = a;
    b.reverse();
    let (ra, ia) = cluster_ratio(&a, Z95, None).unwrap();
    let (rb, ib) = cluster_ratio(&b, Z95, None).unwrap();
    assert!(close(ra, rb, 1e-12) && close(ia.lo, ib.lo, 1e-12) && close(ia.hi, ib.hi, 1e-12));
    // Scaling both n and d of every cluster by k leaves R and its interval unchanged.
    let c: Vec<(f64, f64)> = a.iter().map(|(n, d)| (n * 3.0, d * 3.0)).collect();
    let (rc, ic) = cluster_ratio(&c, Z95, None).unwrap();
    assert!(close(ra, rc, 1e-12) && close(ia.lo, ic.lo, 1e-12));
}

#[test]
fn median_interval_order_statistics() {
    let mut v: Vec<f64> = (1..=100).map(|x| x as f64).collect();
    let (m, i) = median_interval(&mut v, Z95).unwrap();
    assert_eq!(m, 50.5);
    // n = 100: ranks ⌊50 − 9.8⌋ = 40 and ⌈51 + 9.8⌉ = 61.
    assert_eq!((i.lo, i.hi), (40.0, 61.0));
    let mut one = vec![7.0];
    assert_eq!(median_interval(&mut one, Z95).unwrap().1.lo, 7.0);
    assert!(median_interval(&mut [], Z95).is_none());
}

#[test]
fn beta_prior_recovers_population() {
    // 400 units of 200 Bernoulli trials each, true rates spread around 0.3
    // with sd 0.0456 (≈ Beta(30, 70): α + β = 100), drawn with a seeded PRNG
    // so the test is reproducible.
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut units = Vec::new();
    for i in 0..400 {
        let t = (i as f64 + 0.5) / 400.0;
        // Uniform spread with the variance of the target Beta.
        let p = 0.3 + 0.0456 * (t - 0.5) * 12f64.sqrt();
        let k = (0..200).filter(|_| next() < p).count() as f64;
        units.push((k, 200.0));
    }
    let (a, b) = beta_prior(&units).unwrap();
    let mean = a / (a + b);
    assert!(close(mean, 0.3, 0.005), "mean {mean}");
    // α + β within 25 % of 100 (rounding adds a little noise).
    assert!((75.0..125.0).contains(&(a + b)), "α + β = {}", a + b);
    // Shrinkage: 2/2 is pulled towards the population mean, far below 1.
    let s = shrink(2.0, 2.0, a, b);
    assert!(s < 0.35, "{s}");
    // Under 3 units, no prior.
    assert!(beta_prior(&units[..2]).is_none());
    // No spread beyond binomial noise: no prior.
    assert!(beta_prior(&[(50.0, 100.0), (50.0, 100.0), (50.0, 100.0)]).is_none());
}

#[test]
fn welford_matches_two_pass_and_merges() {
    let xs: Vec<f64> = (0..1000)
        .map(|i| ((i * 37) % 101) as f64 * 0.5 + 1e6)
        .collect();
    let mut w = Welford::default();
    xs.iter().for_each(|x| w.push(*x));
    let mean = xs.iter().sum::<f64>() / xs.len() as f64;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (xs.len() - 1) as f64;
    assert!(close(w.mean, mean, 1e-6) && close(w.variance().unwrap(), var, 1e-6));
    let (mut a, mut b) = (Welford::default(), Welford::default());
    xs[..300].iter().for_each(|x| a.push(*x));
    xs[300..].iter().for_each(|x| b.push(*x));
    a.merge(&b);
    assert_eq!(a.n, w.n);
    assert!(close(a.mean, w.mean, 1e-6) && close(a.variance().unwrap(), var, 1e-6));
    assert!(Welford::default().variance().is_none());
}

#[test]
fn robust_scores() {
    let (med, m) = mad(&[1.0, 2.0, 3.0, 4.0, 100.0]).unwrap();
    assert_eq!((med, m), (3.0, 1.0));
    assert!(close(robust_z(5.0, med, m).unwrap(), 1.349, 1e-9));
    // MAD 0 (more than half equal): no robust score rather than infinity.
    let (med, m) = mad(&[2.0, 2.0, 2.0, 9.0]).unwrap();
    assert!(robust_z(9.0, med, m).is_none());
    assert!(z_score(1.0, 1.0, 0.0).is_none());
    assert_eq!(percentile_rank(3.0, &[1.0, 2.0, 3.0, 4.0]), Some(0.625));
}

#[test]
fn ewma_and_entropy() {
    assert_eq!(ewma(&[10.0, 20.0, 20.0], 0.5), vec![10.0, 15.0, 17.5]);
    assert!(ewma(&[], 0.3).is_empty());
    // Uniform over all available choices: 1; one choice only: 0.
    assert!(close(
        normalized_entropy(&[5.0, 5.0, 5.0, 5.0], 4).unwrap(),
        1.0,
        1e-12
    ));
    assert_eq!(normalized_entropy(&[9.0, 0.0, 0.0], 3), Some(0.0));
    // Categories available but never chosen lower the diversity.
    assert!(normalized_entropy(&[5.0, 5.0], 4).unwrap() < 0.51);
    assert!(normalized_entropy(&[], 4).is_none());
    assert!(normalized_entropy(&[3.0], 1).is_none());
}

#[test]
fn angle_is_exact_for_small_angles() {
    // 0.001° apart: acos(u·v) in f32 returns 0 or a coarse value here.
    let a = 0.001f64.to_radians();
    let u = Vec3::X;
    let v = Vec3::new(a.cos() as f32, a.sin() as f32, 0.0);
    let got = angle_deg(u, v).unwrap() as f64;
    assert!(close(got, 0.001, 2e-4), "{got}");
    assert_eq!(angle_deg(Vec3::X, Vec3::X), Some(0.0));
    assert!(close(
        angle_deg(Vec3::X, -Vec3::X).unwrap() as f64,
        180.0,
        1e-4
    ));
    assert!(close(
        angle_deg(Vec3::X, Vec3::Y * 5.0).unwrap() as f64,
        90.0,
        1e-4
    ));
    assert!(angle_deg(Vec3::ZERO, Vec3::X).is_none());
}

#[test]
fn angle_is_invariant_under_rotation_and_scale() {
    let pairs = [
        (Vec3::new(1.0, 0.2, -0.3), Vec3::new(0.9, 0.25, -0.1)),
        (Vec3::new(-0.4, 1.0, 0.0), Vec3::new(0.3, 0.8, 0.5)),
    ];
    let rot = Quat::from_euler(glam::EulerRot::YXZ, 1.1, -0.4, 2.3);
    for (u, v) in pairs {
        let a = angle_deg(u, v).unwrap();
        let b = angle_deg(rot * u, rot * v).unwrap();
        let c = angle_deg(u * 7.0, v * 0.01).unwrap();
        assert!((a - b).abs() < 1e-3 && (a - c).abs() < 1e-4, "{a} {b} {c}");
        // Symmetric.
        assert!((a - angle_deg(v, u).unwrap()).abs() < 1e-6);
    }
}

#[test]
fn reliability_levels() {
    assert_eq!(reliability(0.0, 30.0), Reliability::None);
    assert_eq!(reliability(29.0, 30.0), Reliability::Insufficient);
    assert_eq!(reliability(30.0, 30.0), Reliability::Low);
    assert_eq!(reliability(120.0, 30.0), Reliability::Good);
}

/// Shared vectors: inputs and expected outputs the website's PHP aggregator
/// must reproduce (Project-s-website `tests/Unit/MetricAggregatorTest.php`).
#[test]
fn shared_vectors() {
    let opt = |i: Option<Interval>| i.map(|i| json!([i.lo, i.hi]));
    let mut wil = Vec::new();
    for (k, n) in [
        (8.0, 10.0),
        (0.0, 10.0),
        (10.0, 10.0),
        (1.0, 3.0),
        (180.0, 300.0),
        (0.0, 0.0),
    ] {
        wil.push(json!({"k": k, "n": n, "interval": opt(wilson(k, n, Z95))}));
    }
    let mut clu = Vec::new();
    for (clusters, bounded) in [
        (vec![(10.0, 20.0), (5.0, 10.0), (20.0, 40.0)], false),
        (vec![(1.0, 2.0), (30.0, 100.0)], true),
        (vec![(3.0, 10.0), (7.0, 12.0), (1.0, 9.0), (5.0, 5.0)], true),
        (vec![(1200.0, 16.0), (2100.0, 24.0), (900.0, 13.0)], false),
        (vec![(3.0, 10.0)], true),
    ] {
        let out = cluster_ratio(&clusters, Z95, bounded.then_some((0.0, 1.0)));
        clu.push(json!({
            "clusters": clusters.iter().map(|c| [c.0, c.1]).collect::<Vec<_>>(),
            "bounded": bounded,
            "ratio": out.map(|o| o.0),
            "interval": out.map(|o| json!([o.1.lo, o.1.hi])),
        }));
    }
    let mut med = Vec::new();
    for v in [
        vec![3.0, 1.0, 2.0],
        vec![5.0, 1.0, 4.0, 2.0],
        (1..=100).map(|x| x as f64).collect::<Vec<_>>(),
        vec![],
    ] {
        let mut s = v.clone();
        let out = median_interval(&mut s, Z95);
        med.push(json!({"values": v, "median": out.map(|o| o.0), "interval": out.map(|o| json!([o.1.lo, o.1.hi]))}));
    }
    let got = json!({"z": Z95, "wilson": wil, "cluster_ratio": clu, "median": med});
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/vectors/inference.json");
    if std::env::var_os("UPDATE_VECTORS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        return;
    }
    let want: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("run with UPDATE_VECTORS=1"))
            .unwrap();
    assert_eq!(
        got, want,
        "inference changed: regenerate the vectors and update the website"
    );
}
