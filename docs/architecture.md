# Architecture de l'analyse des matchs

État au 04/12/2026. Les mesures citées sont dans [benchmarks.md](benchmarks.md).

## 1. Audit de l'existant (ce qui sert de fondation)

| Élément | Où | État constaté |
|---|---|---|
| Conteneur de replay `PSRP` v1 | Project-s-protocol `ps-replay` | Trames auto-vérifiées (FNV-1a), fichier coupé lisible jusqu'à la dernière trame complète |
| Enregistrement des entrées | Project-s-simulation `ps_sim_net::record` | En-tête (version, carte, règles, graine, empreinte des données) + entrées par tick (commandes joueurs, arrivées/départs, achats, admin). Relecture (`play`) testée dans `replay_reproduces_the_match` |
| Enregistrement côté serveur | Project-s-server `server.rs` (`--replays DIR`) | Actif dans `deploy/systemd`, `deploy/docker`, et dans Project-s-infra (Compose, Helm, Agones). Le serveur embarqué du client enregistre aussi |
| Événements de simulation | `ps_sim::GameEvent` | Tir, dégâts, kill (arme, headshot, pénétration, assistant), spawn, grenades, smoke, flash, feu, bombe (plant/defuse/explosion/drop/pickup, début de plant/defuse), phases de round, fin de round (raison, MVP), fin de match, pas, saut, atterrissage, rechargement, zoom, achat, chat |
| Rapport de tir | `ps_sim::ShotReport` | Origine, direction, angles, recul, indice de spray, dispersion, vitesse et contact au sol au tir, rembobinage (lag compensation), surfaces traversées, impact (victime, zone, distance, dégâts) |
| Compteurs | `Player::stats` | kills, morts, assists, headshots, dégâts, tirs, touches, MVP, score |
| Visibilité | `Sim::visible(a, b)`, `ps-visibility` (serveur, PIM) | Ligne de vue géométrique ; PIM pour ne pas divulguer les positions cachées |
| Contrats back-end | `ps-core-protocol` | `MatchResult`, `PlayerResult`, événements `MATCH_*` avec idempotence par `match_id` ; **aucun service ne les implémente** (Project-s-core est prévu, pas créé) |
| Site | Project-s-website (Laravel 13, Inertia, React 19, SSR) | Site vitrine sans base de données ni comptes ; plans SVG des cartes générés depuis le contenu (coordonnées monde X/Z) |

Conséquences :
1. **Aucune instrumentation supplémentaire n'est nécessaire dans la boucle de jeu** pour l'essentiel des statistiques : tout est reconstruit par re-simulation.
2. Les comptes, le matchmaking, l'Elo/MMR et les résultats officiels **n'existent pas encore** : ils dépendent de Project-s-core. Ce dépôt n'invente ni comptes ni classement ; il produit les données qu'un Core consommera.

## 2. Choix du replay : entrées + re-simulation, sorties dérivées en snapshots

| Approche | Fidélité | Coût serveur | Recherche temporelle | Compatibilité entre versions |
|---|---|---|---|---|
| Entrées seules (existant) | Exacte tant que les données et le code sont identiques (vérifié : hachage d'état final identique, et ici compteurs dérivés = compteurs de la simulation) | Minimal (déjà en place) | Lente (re-simulation depuis le début) | Nulle si le code ou les données changent |
| Snapshots autoritaires enregistrés par le serveur | Exacte | Plus élevé (état complet par tick) | Rapide | Bonne |
| **Hybride retenu** | Exacte : les snapshots sont produits par re-simulation | **Inchangé** | Rapide (piste `PSWR` par round) | Bonne : une fois analysé, le match ne dépend plus de la version du jeu |

Le serveur continue d'enregistrer les entrées ; l'analyse, faite avec **la même version** de la simulation et des données, produit une piste d'états échantillonnés (`PSWR`) et un journal d'événements (`match.json`). Ces sorties sont autonomes : un match analysé reste lisible après une mise à jour du jeu, sans re-simuler.

Politique de compatibilité :
- `ps-analytics` dépend de Project-s-simulation **avec calcul déterministe entre plateformes** (`ps_types::DetMath`, branches `fix/deterministic-math` de Project-s-protocol et Project-s-simulation, épinglées par révision en attendant leur version), contenu v0.5.0.
- **Constat mesuré** : avec la simulation v0.3.0 (celle du client 0.1.0-alpha.8 et du serveur), les mêmes replays donnent des matchs différents selon la machine qui les re-simule (CI ubuntu-22.04/glibc 2.35 contre glibc 2.43 en local : temps forts, statistiques et trajectoires diffèrent, l’erreur de la piste dépasse 37 unités). Cause : `sin`, `cos`, `exp`, `powf`… appellent la libm de l'hôte, dont les derniers bits varient. Conséquence : un replay enregistré par le jeu actuel ne peut être analysé fidèlement que sur une machine à la libm identique à celle qui l'a enregistré. Avec DetMath (crate `libm`, Rust pur), les références enregistrées en local passent à l'identique sur la CI.
- L'analyse refuse un replay dont l'empreinte des données diffère (`AnalyzeError::Fingerprint`) : pas de résultat faux silencieux.
- À chaque changement de version de la simulation, les replays en attente doivent être analysés par un binaire `ps-analyze` de l'ancienne version (on conserve un binaire par version de simulation ; à automatiser dans le worker).
- Les sorties portent `analysis_version`, `game_version`, `data_fingerprint`.

## 3. Pipeline post-match

```text
1 serveur : fin du match ─► recorder.finish() ─► fichier .psrp fermé
2 transfert : .psrp ─► stockage objet (clé = match_id = SHA-256 du fichier)        [à faire : Core / infra]
3 job : ps-analyze analyze <psrp> --out <dir>  (un worker, hors des serveurs de jeu)
4       re-simulation ─► collecte ─► stats ─► S-Rating ─► highlights ─► validation
5       écriture atomique : chunks PSWR, shots.json, damage.json, sightings.json, puis match.json en dernier
6 publication : le site lit <dir>/<match_id>/match.json et sert les chunks
```

États d'un match (à porter par le futur Core ; `match.json` contient déjà ce qu'il faut pour les déterminer) :
`recording → uploaded → analysing → analysed` (validation OK) | `analysed_with_warnings` (validation en échec : affiché avec avertissement, exclu des agrégats) | `failed` (`AnalyzeError`, nouvelle tentative possible) | `incompatible` (empreinte).

Fiabilité :
- **Idempotence** : `match_id` = SHA-256 du fichier ; ré-analyser le même fichier donne un document identique octet pour octet (testé dans `tests/golden.rs`).
- **Écriture atomique** : chaque fichier est écrit dans un `.tmp` puis renommé ; `match.json` est écrit en dernier, sa présence signifie « dossier complet ».
- **Fichier coupé** (crash serveur) : analysé jusqu'à la dernière trame complète, `meta.truncated = true`, vérification `complete_file` en échec.

## 4. Stockage (proposition, à valider avec le Core)

- Replays `.psrp` : stockage objet compatible S3, compressés zstd (mesure : 60,2 Mo bruts → 13,3 Mo pour 10 joueurs pendant 25 min).
- Sorties d'analyse : stockage objet ou disque servi par nginx avec compression ; ~1,3 Mo gzip par match de 28 rounds.
- Agrégats (profils, méta) : PostgreSQL du Core, alimenté depuis `match.json`. ClickHouse seulement si les volumes le justifient.

## 5. Ce que l'analyse ne fait pas (encore)

- Pas de comptes : un joueur est identifié par son slot et son pseudo dans le match. Le lien avec un `AccountId` viendra du Core (le serveur officiel connaîtra le ticket du joueur).
- Pas de vue « informations accessibles au joueur » : `Sim::visible` permet de la calculer ; non implémentée dans cette version.
- Statistiques non disponibles faute d'événement : voir [data-matrix.md](data-matrix.md#événements-manquants).

## 6. Coût de l'enregistrement dans le tick du serveur (mesuré)

Dans `Project-s-server/crates/ps-server/src/server.rs`, `recorder.step()` (encodage postcard + `BufWriter<File>` de 8 Kio) s'exécute dans le thread du tick, avant le début de la mesure `t0` : son coût n'apparaît pas dans les statistiques de tick du serveur.

Mesure (VPS 4 vCPU partagé, 10 joueurs, 171 941 ticks, fichier réel, deux exécutions) : moyenne 2,1 µs, p99 13–14 µs, p99,9 25–29 µs, max 0,9–1,4 ms, 20–21 pas au-dessus de 100 µs. Une variante qui confie l'écriture disque à un thread dédié (file bornée, échec au lieu de bloquer) a été prototypée et mesurée dans les mêmes conditions : moyenne 2,5 µs, p99 9,4–9,6 µs, max 2,3–2,4 ms, 12–16 pas au-dessus de 100 µs. Les pics de l'ordre de la milliseconde existent dans les deux cas (bruit d'ordonnancement de la machine, pas l'écriture disque) : **gain non démontré, la variante n'a pas été intégrée**. À remesurer sur la machine de production avant d'y revenir.
