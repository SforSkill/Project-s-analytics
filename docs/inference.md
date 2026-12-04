# Incertitude, petits échantillons et scores robustes

Implémentation : `crates/ps-analytics/src/inference.rs`. Tests : `tests/inference.rs`. Le site reproduit `wilson`, `cluster_ratio` et `median_interval` et les vérifie sur `tests/vectors/inference.json`.

Tout est déterministe : pas de rééchantillonnage aléatoire, une valeur recalculée est identique.

## Ce qui est affiché avec chaque valeur

Valeur, nombre d'observations (dénominateur ou taille d'échantillon), nombre de matchs, intervalle à 95 %, niveau de fiabilité. Une métrique sans observation est **indisponible**, jamais 0.

| Fiabilité | Règle |
|---|---|
| `none` | 0 observation |
| `insufficient` | sous l'échantillon minimal de la métrique : affichée, jamais comparée ni classée |
| `low` | du minimum à 4 × le minimum |
| `good` | au-delà |

## Intervalles

**Proportion dans un seul match : Wilson.** Pour k succès sur n essais, p = k/n :

```
centre = (p + z²/2n) / (1 + z²/n)
demi   = z · √(p(1−p)/n + z²/4n²) / (1 + z²/n)
```

Wilson suppose des essais indépendants. Les tirs d'un même match ne le sont pas (même joueur, même arme, mêmes adversaires) : c'est pourquoi, dès deux matchs, on utilise l'intervalle groupé.

**Ratio sur plusieurs matchs : estimateur de ratio groupé par match.** Chaque match i donne (nᵢ, dᵢ). R = Σnᵢ / Σdᵢ, et par linéarisation :

```
Var(R) ≈ m/(m−1) · Σ(nᵢ − R·dᵢ)² / (Σdᵢ)²
```

avec m le nombre de matchs qui ont un dénominateur. L'intervalle est R ± z·√Var, borné à [0, 1] pour une proportion. Le match est l'unité indépendante : 300 tirs dans un match ne valent pas 300 observations indépendantes.

**Médiane : statistiques d'ordre.** Sur n valeurs triées, l'intervalle va de la valeur de rang ⌊n/2 − z√n/2⌋ à celle de rang ⌈1 + n/2 + z√n/2⌉ (rangs à partir de 1, bornés). Sans hypothèse de distribution.

## Lissage bayésien (prêt, en attente de données)

`beta_prior` ajuste une loi Beta(α, β) à une population de proportions (kᵢ, nᵢ) par la méthode des moments, en retirant le bruit binomial attendu (m · μ(1 − μ) / N) de la variance observée. `shrink(k, n, α, β) = (k + α)/(n + α + β)`.

Exemple de test : 2/2 face à une population centrée sur 0,3 donne une estimation sous 0,35. Aucune valeur α, β n'est figée : elles seront ajustées sur une population de joueurs humains pertinente (même rang, même mode). Tant qu'il n'y a pas cette population, rien n'est lissé à l'affichage.

## Scores normalisés

| Score | Formule | Cas particulier |
|---|---|---|
| z | (x − moyenne) / écart-type | écart-type 0 → indisponible |
| z robuste | 0,6745 · (x − médiane) / MAD | MAD 0 → indisponible |
| Percentile | (valeurs < x + ½ · valeurs = x) / n | population vide → indisponible |

Les valeurs brutes restent toujours affichées à côté d'un score normalisé. Les percentiles et z ne sont calculés qu'à l'intérieur d'une même version de métrique.

## Autres outils

- **Welford** : moyenne et variance en flux, fusionnables (agrégation incrémentale).
- **EWMA** : eₜ = α·xₜ + (1 − α)·eₜ₋₁, initialisée sur la première valeur. Utilisée par les tendances du site.
- **Entropie normalisée** : H / ln(k) où k est le nombre de choix **disponibles**, pas seulement observés.
- **Angle** : `atan2(|u×v|, u·v)` en f64 avec la libm déterministe ; invariant par rotation et par échelle (testé).
