//! Clustering and projection for Player DNA: standardisation, PCA, k-means++,
//! Gaussian mixtures (diagonal covariances), Ward hierarchical clustering and
//! HDBSCAN, with the silhouette and the BIC to choose a number of groups.
//!
//! Version `0.1`. Every algorithm is deterministic (seeded splitmix64), has
//! no dependency and works on a few thousand players of a few dozen axes.
//! Ward and HDBSCAN are O(n²) in memory and O(n²)–O(n³) in time: bounded by
//! [`MAX_POINTS`]. The groups describe *styles in the data*; they are not
//! ranks and carry no judgement (`docs/player-dna.md`).

use serde::{Deserialize, Serialize};

pub const VERSION: &str = "0.1";
/// Ward and HDBSCAN refuse more points than this (quadratic memory).
pub const MAX_POINTS: usize = 3000;

/// Deterministic generator (splitmix64).
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9e37_79b9_7f4a_7c15)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.f64() * n as f64) as usize % n.max(1)
    }
}

fn d2(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum()
}

/// Column means and standard deviations; columns of zero variance get sd 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scaler {
    pub mean: Vec<f64>,
    pub sd: Vec<f64>,
}

impl Scaler {
    pub fn fit(x: &[Vec<f64>]) -> Scaler {
        let d = x.first().map_or(0, Vec::len);
        let n = x.len().max(1) as f64;
        let mut mean = vec![0.0; d];
        for r in x {
            for (m, v) in mean.iter_mut().zip(r) {
                *m += v / n;
            }
        }
        let mut sd = vec![0.0; d];
        for r in x {
            for j in 0..d {
                sd[j] += (r[j] - mean[j]).powi(2) / n;
            }
        }
        let sd = sd
            .into_iter()
            .map(|v| if v > 1e-12 { v.sqrt() } else { 1.0 })
            .collect();
        Scaler { mean, sd }
    }
    pub fn apply(&self, r: &[f64]) -> Vec<f64> {
        r.iter()
            .enumerate()
            .map(|(j, v)| (v - self.mean[j]) / self.sd[j])
            .collect()
    }
    pub fn transform(&self, x: &[Vec<f64>]) -> Vec<Vec<f64>> {
        x.iter().map(|r| self.apply(r)).collect()
    }
}

/// Eigen-decomposition of a symmetric matrix (cyclic Jacobi). Returns
/// eigenvalues in decreasing order and the matching unit eigenvectors.
pub fn sym_eigen(a: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a.len();
    let mut m: Vec<Vec<f64>> = a.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
        .collect();
    for _ in 0..100 {
        let off: f64 = (0..n)
            .flat_map(|i| (0..n).filter(move |&j| j != i).map(move |j| (i, j)))
            .map(|(i, j)| m[i][j] * m[i][j])
            .sum();
        if off < 1e-20 {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if m[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in m.iter_mut() {
                    let (mkp, mkq) = (row[p], row[q]);
                    row[p] = c * mkp - s * mkq;
                    row[q] = s * mkp + c * mkq;
                }
                for k in 0..n {
                    let (mpk, mqk) = (m[p][k], m[q][k]);
                    m[p][k] = c * mpk - s * mqk;
                    m[q][k] = s * mpk + c * mqk;
                }
                for row in v.iter_mut() {
                    let (vp, vq) = (row[p], row[q]);
                    row[p] = c * vp - s * vq;
                    row[q] = s * vp + c * vq;
                }
            }
        }
    }
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| m[b][b].total_cmp(&m[a][a]));
    let values = idx.iter().map(|&i| m[i][i]).collect();
    let vectors = idx
        .iter()
        .map(|&i| (0..n).map(|k| v[k][i]).collect())
        .collect();
    (values, vectors)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pca {
    /// Unit components, strongest first; sign fixed so the largest loading is positive.
    pub components: Vec<Vec<f64>>,
    /// Share of the variance of each component.
    pub explained: Vec<f64>,
    pub scores: Vec<Vec<f64>>,
}

/// PCA of (already standardised) rows, `k` components.
pub fn pca(x: &[Vec<f64>], k: usize) -> Pca {
    let d = x.first().map_or(0, Vec::len);
    let n = x.len().max(2) as f64;
    let mean: Vec<f64> = (0..d)
        .map(|j| x.iter().map(|r| r[j]).sum::<f64>() / x.len().max(1) as f64)
        .collect();
    let mut cov = vec![vec![0.0; d]; d];
    for r in x {
        for i in 0..d {
            for j in 0..d {
                cov[i][j] += (r[i] - mean[i]) * (r[j] - mean[j]) / (n - 1.0);
            }
        }
    }
    let (vals, mut vecs) = sym_eigen(&cov);
    let total: f64 = vals.iter().map(|v| v.max(0.0)).sum::<f64>().max(1e-300);
    let k = k.min(d);
    vecs.truncate(k);
    for v in vecs.iter_mut() {
        let big = v
            .iter()
            .cloned()
            .fold(0.0f64, |a, b| if b.abs() > a.abs() { b } else { a });
        if big < 0.0 {
            v.iter_mut().for_each(|x| *x = -*x);
        }
    }
    let scores = x
        .iter()
        .map(|r| {
            vecs.iter()
                .map(|c| {
                    c.iter()
                        .zip(r)
                        .zip(&mean)
                        .map(|((c, v), m)| c * (v - m))
                        .sum()
                })
                .collect()
        })
        .collect();
    Pca {
        explained: vals.iter().take(k).map(|v| v.max(0.0) / total).collect(),
        components: vecs,
        scores,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KMeans {
    pub centroids: Vec<Vec<f64>>,
    pub labels: Vec<usize>,
    pub inertia: f64,
}

fn assign(x: &[Vec<f64>], c: &[Vec<f64>]) -> (Vec<usize>, f64) {
    let mut inertia = 0.0;
    let labels = x
        .iter()
        .map(|r| {
            let (best, d) = c
                .iter()
                .enumerate()
                .map(|(i, c)| (i, d2(r, c)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or((0, 0.0));
            inertia += d;
            best
        })
        .collect();
    (labels, inertia)
}

/// k-means with k-means++ seeding; the best of `restarts` runs.
pub fn kmeans(x: &[Vec<f64>], k: usize, seed: u64, restarts: usize) -> KMeans {
    let n = x.len();
    let k = k.clamp(1, n.max(1));
    let mut rng = Rng::new(seed);
    let mut best: Option<KMeans> = None;
    for _ in 0..restarts.max(1) {
        let mut c: Vec<Vec<f64>> = vec![x[rng.below(n)].clone()];
        while c.len() < k {
            let w: Vec<f64> = x
                .iter()
                .map(|r| c.iter().map(|c| d2(r, c)).fold(f64::INFINITY, f64::min))
                .collect();
            let total: f64 = w.iter().sum();
            let mut t = rng.f64() * total;
            let mut pick = n - 1;
            for (i, wi) in w.iter().enumerate() {
                t -= wi;
                if t <= 0.0 {
                    pick = i;
                    break;
                }
            }
            c.push(x[pick].clone());
        }
        let mut labels = vec![usize::MAX; n];
        let mut inertia = 0.0;
        for _ in 0..300 {
            let (l, i) = assign(x, &c);
            inertia = i;
            if l == labels {
                break;
            }
            labels = l;
            let d = x[0].len();
            let mut sum = vec![vec![0.0; d]; k];
            let mut cnt = vec![0usize; k];
            for (r, &l) in x.iter().zip(&labels) {
                cnt[l] += 1;
                for j in 0..d {
                    sum[l][j] += r[j];
                }
            }
            for g in 0..k {
                if cnt[g] > 0 {
                    c[g] = sum[g].iter().map(|s| s / cnt[g] as f64).collect();
                } else {
                    c[g] = x[rng.below(n)].clone();
                }
            }
        }
        if best.as_ref().is_none_or(|b| inertia < b.inertia) {
            best = Some(KMeans {
                centroids: c,
                labels,
                inertia,
            });
        }
    }
    best.unwrap_or(KMeans {
        centroids: vec![],
        labels: vec![],
        inertia: 0.0,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gmm {
    pub weights: Vec<f64>,
    pub means: Vec<Vec<f64>>,
    /// Diagonal variances.
    pub vars: Vec<Vec<f64>>,
    /// Membership probabilities, one row per point (mixed profiles).
    pub resp: Vec<Vec<f64>>,
    pub log_likelihood: f64,
    /// Bayesian information criterion (lower is better).
    pub bic: f64,
}

/// Variance floor, in standardised units.
const VAR_FLOOR: f64 = 1e-3;

/// Gaussian mixture with diagonal covariances, EM from a k-means start.
pub fn gmm(x: &[Vec<f64>], k: usize, seed: u64) -> Gmm {
    let n = x.len();
    let d = x.first().map_or(0, Vec::len);
    let km = kmeans(x, k, seed, 4);
    let k = km.centroids.len();
    let mut means = km.centroids.clone();
    let mut vars = vec![vec![1.0; d]; k];
    let mut weights = vec![1.0 / k as f64; k];
    let mut resp = vec![vec![0.0; k]; n];
    for (i, &l) in km.labels.iter().enumerate() {
        resp[i][l] = 1.0;
    }
    let mut ll = f64::NEG_INFINITY;
    for it in 0..500 {
        // M step (from the hard k-means assignment on the first pass).
        for g in 0..k {
            let nk: f64 = resp.iter().map(|r| r[g]).sum::<f64>().max(1e-10);
            weights[g] = nk / n as f64;
            for j in 0..d {
                let m = resp.iter().zip(x).map(|(r, p)| r[g] * p[j]).sum::<f64>() / nk;
                let v = resp
                    .iter()
                    .zip(x)
                    .map(|(r, p)| r[g] * (p[j] - m).powi(2))
                    .sum::<f64>()
                    / nk;
                means[g][j] = m;
                vars[g][j] = v.max(VAR_FLOOR);
            }
        }
        // E step.
        let mut new_ll = 0.0;
        for (i, p) in x.iter().enumerate() {
            let logp: Vec<f64> = (0..k)
                .map(|g| {
                    weights[g].max(1e-300).ln()
                        - 0.5
                            * (0..d)
                                .map(|j| {
                                    (2.0 * std::f64::consts::PI * vars[g][j]).ln()
                                        + (p[j] - means[g][j]).powi(2) / vars[g][j]
                                })
                                .sum::<f64>()
                })
                .collect();
            let mx = logp.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let s: f64 = logp.iter().map(|l| (l - mx).exp()).sum();
            new_ll += mx + s.ln();
            for g in 0..k {
                resp[i][g] = (logp[g] - mx).exp() / s;
            }
        }
        if it > 0 && (new_ll - ll).abs() < 1e-8 * new_ll.abs().max(1.0) {
            ll = new_ll;
            break;
        }
        ll = new_ll;
    }
    let params = (k - 1) + 2 * k * d;
    Gmm {
        bic: params as f64 * (n as f64).ln() - 2.0 * ll,
        weights,
        means,
        vars,
        resp,
        log_likelihood: ll,
    }
}

/// Mean silhouette (−1…1); points labelled `usize::MAX` (noise) are skipped.
pub fn silhouette(x: &[Vec<f64>], labels: &[usize]) -> Option<f64> {
    let groups: std::collections::BTreeSet<usize> = labels
        .iter()
        .copied()
        .filter(|&l| l != usize::MAX)
        .collect();
    if groups.len() < 2 {
        return None;
    }
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for (i, p) in x.iter().enumerate() {
        let li = labels[i];
        if li == usize::MAX {
            continue;
        }
        let mut by: std::collections::BTreeMap<usize, (f64, usize)> = Default::default();
        for (j, q) in x.iter().enumerate() {
            if i == j || labels[j] == usize::MAX {
                continue;
            }
            let e = by.entry(labels[j]).or_insert((0.0, 0));
            e.0 += d2(p, q).sqrt();
            e.1 += 1;
        }
        let Some(&(sa, na)) = by.get(&li) else {
            continue;
        };
        if na == 0 {
            continue;
        }
        let a = sa / na as f64;
        let b = by
            .iter()
            .filter(|(g, _)| **g != li)
            .map(|(_, (s, c))| s / *c as f64)
            .fold(f64::INFINITY, f64::min);
        sum += (b - a) / a.max(b).max(1e-300);
        cnt += 1;
    }
    (cnt > 0).then(|| sum / cnt as f64)
}

/// One merge of the hierarchy: clusters `a` and `b` (indices < n are points,
/// n + i is the cluster made by merge i) at `height`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Merge {
    pub a: usize,
    pub b: usize,
    pub height: f64,
    pub size: usize,
}

/// Ward agglomerative clustering (Lance–Williams update).
pub fn ward(x: &[Vec<f64>]) -> Result<Vec<Merge>, String> {
    let n = x.len();
    if n > MAX_POINTS {
        return Err(format!("ward : {n} points, au plus {MAX_POINTS}"));
    }
    // Squared Euclidean distances; Ward works on them.
    let mut dist = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in i + 1..n {
            let v = d2(&x[i], &x[j]);
            dist[i][j] = v;
            dist[j][i] = v;
        }
    }
    let mut active: Vec<bool> = vec![true; n];
    let mut size = vec![1usize; n];
    let mut id: Vec<usize> = (0..n).collect();
    let mut merges = Vec::with_capacity(n.saturating_sub(1));
    for step in 0..n.saturating_sub(1) {
        let mut best = (usize::MAX, usize::MAX, f64::INFINITY);
        for i in 0..n {
            if !active[i] {
                continue;
            }
            for j in i + 1..n {
                if active[j] && dist[i][j] < best.2 {
                    best = (i, j, dist[i][j]);
                }
            }
        }
        let (i, j, dij) = best;
        let (si, sj) = (size[i] as f64, size[j] as f64);
        for k in 0..n {
            if !active[k] || k == i || k == j {
                continue;
            }
            let sk = size[k] as f64;
            let v = ((si + sk) * dist[i][k] + (sj + sk) * dist[j][k] - sk * dij) / (si + sj + sk);
            dist[i][k] = v;
            dist[k][i] = v;
        }
        merges.push(Merge {
            a: id[i].min(id[j]),
            b: id[i].max(id[j]),
            height: dij.max(0.0).sqrt(),
            size: size[i] + size[j],
        });
        active[j] = false;
        size[i] += size[j];
        id[i] = n + step;
    }
    Ok(merges)
}

/// Labels of the `k` clusters obtained by undoing the last `k − 1` merges.
pub fn cut(merges: &[Merge], n: usize, k: usize) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..n + merges.len()).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let keep = merges.len().saturating_sub(k.saturating_sub(1));
    for (s, m) in merges.iter().take(keep).enumerate() {
        let (ra, rb) = (find(&mut parent, m.a), find(&mut parent, m.b));
        parent[ra] = n + s;
        parent[rb] = n + s;
    }
    let mut map = std::collections::BTreeMap::new();
    (0..n)
        .map(|i| {
            let r = find(&mut parent, i);
            let next = map.len();
            *map.entry(r).or_insert(next)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hdbscan {
    /// Cluster per point, `usize::MAX` for noise.
    pub labels: Vec<usize>,
    /// Strength of membership, 0–1 (0 for noise).
    pub probabilities: Vec<f64>,
    /// Stability of each selected cluster.
    pub stability: Vec<f64>,
}

/// HDBSCAN: mutual-reachability minimum spanning tree, condensed tree with
/// `min_cluster_size`, clusters chosen by excess of mass.
pub fn hdbscan(
    x: &[Vec<f64>],
    min_cluster_size: usize,
    min_samples: usize,
) -> Result<Hdbscan, String> {
    let n = x.len();
    if n > MAX_POINTS {
        return Err(format!("hdbscan : {n} points, au plus {MAX_POINTS}"));
    }
    let mcs = min_cluster_size.max(2);
    if n < mcs {
        return Ok(Hdbscan {
            labels: vec![usize::MAX; n],
            probabilities: vec![0.0; n],
            stability: vec![],
        });
    }
    let dist = |i: usize, j: usize| d2(&x[i], &x[j]).sqrt();
    let ms = min_samples.clamp(1, n - 1);
    let core: Vec<f64> = (0..n)
        .map(|i| {
            let mut d: Vec<f64> = (0..n).filter(|&j| j != i).map(|j| dist(i, j)).collect();
            d.sort_by(f64::total_cmp);
            d[ms - 1]
        })
        .collect();
    let mreach = |i: usize, j: usize| dist(i, j).max(core[i]).max(core[j]);
    // Prim's MST on the complete mutual-reachability graph.
    let mut in_tree = vec![false; n];
    let mut best = vec![f64::INFINITY; n];
    let mut from = vec![0usize; n];
    let mut edges: Vec<(f64, usize, usize)> = Vec::with_capacity(n - 1);
    let mut cur = 0;
    in_tree[0] = true;
    for _ in 1..n {
        for j in 0..n {
            if !in_tree[j] {
                let w = mreach(cur, j);
                if w < best[j] {
                    best[j] = w;
                    from[j] = cur;
                }
            }
        }
        let (next, _) = (0..n)
            .filter(|&j| !in_tree[j])
            .map(|j| (j, best[j]))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        edges.push((best[next], from[next], next));
        in_tree[next] = true;
        cur = next;
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Single-linkage tree: node n+i joins the two roots of edge i.
    let total = 2 * n - 1;
    let mut parent: Vec<usize> = (0..total).collect();
    let mut children: Vec<Option<(usize, usize, f64)>> = vec![None; total];
    let mut size = vec![1usize; total];
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for (s, &(w, a, b)) in edges.iter().enumerate() {
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        let node = n + s;
        parent[ra] = node;
        parent[rb] = node;
        children[node] = Some((ra, rb, w));
        size[node] = size[ra] + size[rb];
    }
    let root = total - 1;
    // Condensed tree: clusters with their birth λ, and for every point the λ
    // at which it leaves its cluster.
    struct C {
        birth: f64,
        stability: f64,
        children: Vec<usize>,
        points: Vec<(usize, f64)>,
    }
    let lam = |w: f64| if w > 0.0 { 1.0 / w } else { f64::INFINITY };
    let mut clusters: Vec<C> = vec![C {
        birth: 0.0,
        stability: 0.0,
        children: vec![],
        points: vec![],
    }];
    let mut stack = vec![(root, 0usize)];
    fn leaves(node: usize, n: usize, ch: &[Option<(usize, usize, f64)>], out: &mut Vec<usize>) {
        let mut st = vec![node];
        while let Some(v) = st.pop() {
            if v < n {
                out.push(v);
            } else if let Some((a, b, _)) = ch[v] {
                st.push(a);
                st.push(b);
            }
        }
    }
    while let Some((node, c)) = stack.pop() {
        let Some((a, b, w)) = children[node] else {
            clusters[c].points.push((node, f64::INFINITY));
            continue;
        };
        let l = lam(w);
        let (big_a, big_b) = (size[a] >= mcs, size[b] >= mcs);
        match (big_a, big_b) {
            (true, true) => {
                for child in [a, b] {
                    let id = clusters.len();
                    clusters.push(C {
                        birth: l,
                        stability: 0.0,
                        children: vec![],
                        points: vec![],
                    });
                    clusters[c].children.push(id);
                    stack.push((child, id));
                }
            }
            (true, false) | (false, true) => {
                let (keep, drop) = if big_a { (a, b) } else { (b, a) };
                let mut pts = Vec::new();
                leaves(drop, n, &children, &mut pts);
                clusters[c].points.extend(pts.into_iter().map(|p| (p, l)));
                stack.push((keep, c));
            }
            (false, false) => {
                let mut pts = Vec::new();
                leaves(node, n, &children, &mut pts);
                clusters[c].points.extend(pts.into_iter().map(|p| (p, l)));
            }
        }
    }
    // Stability = Σ (λ_leave − λ_birth) over the points of the cluster and of
    // its descendants until they split (children's sizes count at their birth).
    for i in 0..clusters.len() {
        let birth = clusters[i].birth;
        let mut s: f64 = clusters[i]
            .points
            .iter()
            .map(|(_, l)| (l.min(1e12) - birth).max(0.0))
            .sum();
        for &ch in &clusters[i].children {
            let cnt = count_points(&clusters, ch);
            s += cnt as f64 * (clusters[ch].birth - birth).max(0.0);
        }
        clusters[i].stability = s;
    }
    fn count_points(cl: &[C], i: usize) -> usize {
        cl[i].points.len()
            + cl[i]
                .children
                .iter()
                .map(|&c| count_points(cl, c))
                .sum::<usize>()
    }
    // Excess of mass, bottom-up; the root is never selected.
    let mut selected = vec![false; clusters.len()];
    let mut best_s = vec![0.0; clusters.len()];
    for i in (0..clusters.len()).rev() {
        let child_sum: f64 = clusters[i].children.iter().map(|&c| best_s[c]).sum();
        if clusters[i].children.is_empty() || clusters[i].stability >= child_sum {
            best_s[i] = clusters[i].stability;
            selected[i] = i != 0 || clusters.len() == 1;
            let mut st = clusters[i].children.clone();
            while let Some(c) = st.pop() {
                selected[c] = false;
                st.extend(clusters[c].children.iter().copied());
            }
        } else {
            best_s[i] = child_sum;
        }
    }
    if clusters.len() > 1 {
        selected[0] = false;
    }
    let mut labels = vec![usize::MAX; n];
    let mut prob = vec![0.0; n];
    let mut stability = Vec::new();
    for (i, sel) in selected.iter().enumerate() {
        if !*sel {
            continue;
        }
        let g = stability.len();
        stability.push(clusters[i].stability);
        let mut st = vec![i];
        let mut members: Vec<(usize, f64)> = Vec::new();
        while let Some(c) = st.pop() {
            members.extend(clusters[c].points.iter().copied());
            for &ch in &clusters[c].children {
                // Points of sub-clusters leave at the sub-cluster's death; use its birth.
                let b = clusters[ch].birth;
                let mut pts = Vec::new();
                collect(&clusters, ch, &mut pts);
                members.extend(pts.into_iter().map(|p| (p, b)));
            }
        }
        let max_l = members
            .iter()
            .map(|(_, l)| if l.is_finite() { *l } else { 0.0 })
            .fold(0.0, f64::max);
        for (p, l) in members {
            labels[p] = g;
            prob[p] = if !l.is_finite() || max_l <= 0.0 {
                1.0
            } else {
                (l / max_l).min(1.0)
            };
        }
    }
    fn collect(cl: &[C], i: usize, out: &mut Vec<usize>) {
        out.extend(cl[i].points.iter().map(|(p, _)| *p));
        for &c in &cl[i].children {
            collect(cl, c, out);
        }
    }
    Ok(Hdbscan {
        labels,
        probabilities: prob,
        stability,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three well separated blobs of 30 points each, plus 5 far outliers.
    fn blobs(seed: u64) -> (Vec<Vec<f64>>, Vec<usize>) {
        let mut r = Rng::new(seed);
        let centres = [[0.0, 0.0, 0.0], [8.0, 8.0, 0.0], [-8.0, 6.0, 5.0]];
        let mut x = Vec::new();
        let mut truth = Vec::new();
        for (g, c) in centres.iter().enumerate() {
            for _ in 0..30 {
                // Sum of uniforms ≈ normal, sd ≈ 0.7.
                x.push(
                    c.iter()
                        .map(|m| m + (0..4).map(|_| r.f64() - 0.5).sum::<f64>() * 1.2)
                        .collect(),
                );
                truth.push(g);
            }
        }
        (x, truth)
    }

    /// Adjusted for label permutation: share of pairs on which two labelings agree.
    fn rand_index(a: &[usize], b: &[usize]) -> f64 {
        let mut agree = 0;
        let mut total = 0;
        for i in 0..a.len() {
            for j in i + 1..a.len() {
                total += 1;
                if (a[i] == a[j]) == (b[i] == b[j]) {
                    agree += 1;
                }
            }
        }
        agree as f64 / total as f64
    }

    #[test]
    fn kmeans_gmm_ward_and_hdbscan_find_the_blobs() {
        let (x, truth) = blobs(7);
        let km = kmeans(&x, 3, 1, 5);
        assert!(rand_index(&km.labels, &truth) > 0.99);
        let g = gmm(&x, 3, 1);
        let hard: Vec<usize> = g
            .resp
            .iter()
            .map(|r| (0..3).max_by(|&a, &b| r[a].total_cmp(&r[b])).unwrap())
            .collect();
        assert!(rand_index(&hard, &truth) > 0.99);
        assert!((g.weights.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        // BIC prefers 3 groups over 1 and 6.
        assert!(g.bic < gmm(&x, 1, 1).bic);
        assert!(g.bic < gmm(&x, 6, 1).bic);
        let w = ward(&x).unwrap();
        assert_eq!(w.len(), x.len() - 1);
        assert!(rand_index(&cut(&w, x.len(), 3), &truth) > 0.99);
        let h = hdbscan(&x, 10, 5).unwrap();
        assert_eq!(h.stability.len(), 3, "{:?}", h.labels);
        let noise = h.labels.iter().filter(|&&l| l == usize::MAX).count();
        assert!(noise <= 9, "{noise}");
        let kept: Vec<usize> = (0..x.len())
            .filter(|&i| h.labels[i] != usize::MAX)
            .collect();
        let a: Vec<usize> = kept.iter().map(|&i| h.labels[i]).collect();
        let b: Vec<usize> = kept.iter().map(|&i| truth[i]).collect();
        assert!(rand_index(&a, &b) > 0.99);
        assert!(silhouette(&x, &km.labels).unwrap() > 0.7);
    }

    #[test]
    fn hdbscan_marks_outliers_as_noise() {
        let (mut x, _) = blobs(3);
        x.push(vec![60.0, -60.0, 60.0]);
        x.push(vec![-70.0, 70.0, -40.0]);
        let h = hdbscan(&x, 10, 5).unwrap();
        assert_eq!(h.labels[x.len() - 1], usize::MAX);
        assert_eq!(h.labels[x.len() - 2], usize::MAX);
    }

    #[test]
    fn pca_finds_the_main_direction() {
        let mut r = Rng::new(2);
        let x: Vec<Vec<f64>> = (0..200)
            .map(|_| {
                let t = r.f64() * 10.0;
                vec![t, 2.0 * t + (r.f64() - 0.5) * 0.1, (r.f64() - 0.5) * 0.1]
            })
            .collect();
        let p = pca(&x, 2);
        assert!(p.explained[0] > 0.99);
        let c = &p.components[0];
        assert!((c[1] / c[0] - 2.0).abs() < 0.01, "{c:?}");
        let (vals, _) = sym_eigen(&[vec![2.0, 1.0], vec![1.0, 2.0]]);
        assert!((vals[0] - 3.0).abs() < 1e-9 && (vals[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn deterministic_for_a_seed() {
        let (x, _) = blobs(11);
        assert_eq!(kmeans(&x, 3, 9, 3), kmeans(&x, 3, 9, 3));
        assert_eq!(gmm(&x, 3, 9).resp, gmm(&x, 3, 9).resp);
    }
}
