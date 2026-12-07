# Journal de reprise — Phase 2 (analytics)

Journal persistant : ce qui est fait, où, et ce qui reste. Mis à jour à chaque étape.

## 7 décembre 2026

Fait :
- X-P0-01 : serveur officiel passé en v0.3.0 (`/opt/projet-s`, sauvegardes `.bak-0.2.0-alpha.1-20261207`).
- X-P1-01 : analytics sur sim v0.5.0, contenu v0.6.1, goldens régénérés.
- X-P0-03 : tickets Ed25519 (site) → client (Project-S#40) → serveur (server#15, fichier `<replay>.identity.json`) → analytics (`identity.rs`). Vecteur partagé PHP/Rust.
- X-P0-04 : `ps-analyze ingest` (collecte, stockage adressé par contenu, file JSON, validation, analyse, `matches/`, `meta.json`, retraitement), testé de bout en bout sur 24 matchs simulés.
- D/E/F/G/O : analyse v4 (voir [advanced.md](advanced.md)) ; registre de 251 métriques ([metrics.md](metrics.md)), matrice de traçabilité ([metric-matrix.md](metric-matrix.md)) ; registre des modèles ([models.md](models.md)) ; S-Rating 0.2 ; page de match avancée et page `/meta` du site.

Reste :
- Revue et fusion des PR (sim#16, server#15, Project-S#40, analytics, website), puis tags et repinning des révisions en tags.
- Déploiement de l'ingestion en production (timer systemd, `CORE_TICKET_SEED`, clé `[core]` du serveur, `official_servers`) après les fusions.
- Données humaines : aucun modèle ne peut être validé avant 200 matchs humains de test.
- Métriques prévues restantes (34) : navmesh (zones, espace), télémétrie client, communications, historique (progression), annotations.
- Couverture : 251 métriques déclarées, 217 calculées ; l'objectif 300–500 sans doublons artificiels demande les zones des cartes et la télémétrie client.

## 7 décembre 2026, suite (« fais tout »)

Fait :
- Sous-scores S-Aim … S-Adapt (`scores.rs`), comparés au lobby, sans coefficient choisi à la main ni modèle.
- 35 métriques de contexte (`extra.rs`), le KAST après une défaite, une victoire ou une série de défaites, la prévisibilité (positions répétées) et 2 métriques de duel : le registre passe à **301 métriques, dont 270 calculées**.
- Timeline annotée (`timeline.rs`).
- Méta : rôles, versions, équilibrage, explorateur, classement officiel.
- Site :
  - radar des sous-scores, S-Consistency et S-Growth calculés côté serveur, records ;
  - comparaison de deux profils publics ;
  - profil « Spécialiste des utilitaires » ;
  - timeline sur la page de match ;
  - sections méta.

Reste (bloqué hors code) :
- zones des cartes (navmesh) : positions nommées, stratégies, espace précis ;
- télémétrie client (FPS, ping, pertes) ;
- canal de communication ;
- Core (rangs, saisons) ;
- 200 matchs humains pour valider un modèle.

Le feature store a d'abord été écarté. Il est fait dans la passe suivante.

## 7 décembre 2026, revérification du prompt point par point

J'ai relu le prompt d'origine section par section et confronté chaque point au code. Voici ce qui manquait et qui est maintenant fait :
- **§4 Feature store** : `features.rs`. Chaque match écrit `features.json` à l'ingestion. `models fit|drift --features DIR` relit ces fichiers sans re-simuler les replays.
- **§8 xD** : `duels.execution_quality` et `duels.lost_advantage_rate` (le compteur existait mais n'était pas exposé).
- **§9 Pression** : `clutch.pressure_aim_delta`, `clutch.pressure_movement_delta` et `clutch.pressure_decision_delta`.
- **§10 WPA** : `impact.space_value`, `impact.economic_value` (méthode marginale), `impact.team_enablement` et `impact.contribution_above_expected`.
- **§11 TIS** : ajout du mauvais espacement et de l'exposition prématurée (TIS version 2).
- **§6** : `movement.counter_strafe_timing` et `utility.overlap` étaient marqués « prévus » alors que les données existaient.
- **§15** : scores de test des modèles par cohorte (carte).
- **§18** :
  - tests métamorphiques (ordre des documents, doublement des données, isolation des pools) ;
  - coût par famille (`ps-analyze costs`, `docs/costs.md`). La mesure a divisé par 57 le coût du TIS.
- **§16** (site) : comparaison historique (10 derniers matchs contre les 10 précédents) et comparaison lancée depuis le profil public.
- **Tendances** : `record-bots` date désormais ses replays.

Registre : 312 métriques, dont 283 calculées.

Toujours bloqué hors code :
- **Comparaison entre amis** : il n'existe pas de système d'amis ; une liste d'amis Steam demanderait une clé d'API et un consentement.
- **Comparaison par rang, saisons, classements par rang** : il faut le Core.
- **Zones, stratégies, positions nommées, espace précis** : il faut un navmesh.
- **Événements sonores reçus, réponse aux sons** : il faut l'orientation à chaque tick hors expositions.
- **Taille angulaire, erreur à la hitbox la plus proche** : il faut un moteur de visibilité qui donne la surface des hitboxes.
- **Télémétrie, ping, pertes** : il faut la télémétrie client.
- **Decision Regret** : il faut un contrefactuel joueur et des données humaines.
- **Validation des modèles** : il faut 200 matchs humains.
