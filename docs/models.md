# Registre des modèles

Module `crates/ps-analytics/src/models.rs`, commandes `ps-analyze models fit|drift`.

## Modèles

| Id | Prédit | Variables (lues au moment évalué, jamais après) | Utilisé par |
|---|---|---|---|
| `win` | P(l'attaque gagne le round \| état) | joueurs vivants par camp et différence, PV cumulés, différence d'équipement, bombe posée, temps restant, interaction bombe × temps (`state::WIN_FEATURES`) | WPA, xR, xC |
| `win_limited` | idem, avec l'information de l'interface seulement (vivants, bombe, temps) | `winprob::LIMITED_FEATURES` | analyses de décision (information accessible au joueur) |
| `duel` | P(gagner le duel \| début du duel) | log distance, écarts de PV, d'armure, de valeur d'arme, avance de vue (ms), duel mutuel, erreurs de visée des deux, vitesses, aveuglement, hauteur (`duel::DUEL_FEATURES`) | xD, DAE, sélection des duels |

Régression logistique standardisée, IRLS, pénalité L2 = 1 (`learn::Logistic`). Le duel est enregistré des deux côtés (symétrie), et xD est symétrisé : `xA = (p(A) + 1 − p(B)) / 2`.

## Validation

1. Split **temporel** par match : 60 % des matchs les plus anciens entraînent, 20 % valident, les 20 % les plus récents testent. Aucune ligne d'un match n'est des deux côtés.
2. Scores sur le test : Brier (à comparer au Brier du taux de base), log loss, AUC, pente et ordonnée de calibration (`logit P(y) = a + b·logit p`), 10 classes de fiabilité, intervalle bootstrap du Brier **par match** (500 tirages).
3. Statut :
   - `data_required` : moins de 3 matchs, ou un split vide ; aucun modèle, aucune valeur ;
   - `experimental` : entraîné ou testé avec des bots (y compris les enregistrements `record-bots --as-humans`), ou moins de **200 matchs humains** de test, ou un Brier pas meilleur que le taux de base ;
   - `validated` : sinon.
   **Les données de bots ne valident jamais un modèle** : elles vérifient le pipeline.
4. Dérive : `models drift` compare la distribution des prédictions sur de nouveaux matchs à celle du test (PSI : < 0,1 stable, 0,1–0,25 modérée, > 0,25 forte) et recalcule le Brier.

Chaque document d'analyse liste les modèles utilisés (`advanced.models` : id, version de contenu, statut) ; le site affiche ce statut à côté de chaque valeur fondée sur un modèle.

## État au 7 décembre 2026

Ajusté sur 24 matchs de bots simulés (3 cartes × 8 graines) : `win` Brier de test 0,184 (base 0,244), AUC 0,79, pente de calibration 0,95 ; `duel` Brier 0,190 (base 0,250), AUC 0,78, pente 1,08. Statut `experimental` : **aucune conclusion sur le jeu humain**. PSI sur deux matchs nouveaux : 0,07 et 0,003 (stable).


## Feature store et cohortes (7 décembre 2026)

- **Lecture des caractéristiques** : `models fit --features <matches>` lit les `features.json` écrits par l'ingestion. Un fichier n'est réutilisé que si son format, sa version d'analyse et ses noms de caractéristiques correspondent au code. Sinon, il est compté comme périmé et il faut lancer `ingest reprocess --all`.
- **Scores par cohorte** : chaque modèle enregistre ses scores de test par cohorte (`test_by_cohort`, clé `map:<id>`) : Brier, log loss, calibration et AUC. Un modèle peut être calibré dans l'ensemble et faux sur une carte.
- **Date des enregistrements** : `record-bots` enregistre désormais l'heure de l'enregistrement (`--started-unix 0` pour un replay reproductible octet par octet). Le découpage temporel et les tendances mensuelles de la méta en dépendent.
