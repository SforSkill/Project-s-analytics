# Tests

| Fichier | Contenu |
|---|---|
| `crates/ps-analytics/tests/formulas.rs` | Formules sur des journaux construits à la main : trades (fenêtre 4,9 s / 5,1 s), KAST, ADR, K/D sans mort, ouvertures, team kills, clutchs, ratios vides, S-Rating (joueur de référence = 1,00 ; contribution > kills), format `PSWR` (aller-retour, précision, refus d'un fichier tronqué, coordonnées hors plage signalées) |
| `crates/ps-analytics/tests/coach.rs` | Règles du coach sur des journaux construits à la main : seuils (0,70 exactement ne déclenche pas, 29 tirs non plus), tirs hors live ignorés, touche sur un coéquipier = raté, choix des exemples, ouverture par un team kill, flashs et dégâts sur les coéquipiers, aucun conseil sous 5 rounds |
| `crates/ps-analytics/tests/inference.rs` | Intervalles (Wilson sur valeurs publiées, ratio groupé invariant à l'ordre et à l'échelle, médiane par statistiques d'ordre), prior Beta ajusté sur une population simulée, Welford fusionnable, z robuste (MAD nul → indisponible), EWMA, entropie, angle exact près de 0° et invariant par rotation. Écrit `tests/vectors/inference.json` (vecteurs partagés avec le site, `UPDATE_VECTORS=1`) |
| `crates/ps-analytics/tests/registry.rs` | Registre : ids uniques, 25 catégories couvertes, déclarations complètes, tests référencés existants, joueur vide → ratios indisponibles (jamais 0), ventilations sans double compte, `docs/metrics.md` à jour (`UPDATE_DOCS=1`) |
| `crates/ps-analytics/tests/golden.rs` | Jeu de référence : deux matchs complets de 10 bots enregistrés avec `ps-analyze record-bots --seed 7` (`de_foundry`, `aim_redline_ps`), contenu v0.6.1, simulation v0.5.0. Vérifie toutes les validations croisées, compare le résumé (dont la valeur de chaque métrique du registre) à `tests/golden/*.expected.json`, vérifie que les composantes du registre redonnent exactement les ratios des modules de statistiques, vérifie l'idempotence (deux analyses = même document) et la fidélité de la piste web |
| `crates/ps-analytics/tests/whatif.rs` | Retries contrefactuels sur un match de 60 s enregistré dans le test, une fois en bots et une fois en humains : aucun retry sur les bots, chaque mort d'humain retentée avec sa mort dans la fenêtre enregistrée, branche sans divergence identique à l'enregistrement, longueur des trajectoires, au moins une divergence, déterminisme (deux calculs identiques) ; « tenir la position » ne relâche que les touches de déplacement |

```sh
PS_CONTENT_DIR=../Project-s-content cargo test --workspace --release --locked
```

## Mettre à jour le jeu de référence

Obligatoire quand `.content-version` ou la version de Project-s-simulation change (l'empreinte des données change, l'analyse refuse les anciens replays) :

```sh
for m in de_foundry aim_redline_ps; do
  cargo run --release -p ps-analyze -- record-bots --map $m --bots 10 --seed 7 --out tests/golden/$m-s7.psrp
done
UPDATE_GOLDEN=1 cargo test --release --test golden
git diff tests/golden/   # relire : chaque écart doit s'expliquer par le changement de version
```

Ces matchs sont des matchs de **bots** : données de test et de développement, jamais présentées comme des joueurs réels.
