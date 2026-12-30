<div align="center">

# OpenRPG Forge

### Un moteur de RPG 3D écrit en Rust, avec un rendu natif sous Vulkan

[**Découvrir le site officiel · karenax.net/openrpgforge**](https://karenax.net/openrpgforge/) · [Avancement](#avancement) · [Architecture](#architecture) · [Contribuer](#rejoindre-la-forge)

[![Le nouvel atelier 3D Vulkan du Studio sur la côte de Tidewater](https://karenax.net/openrpgforge/assets/captures/studio-vulkan.jpg)](https://karenax.net/openrpgforge/studio.html)

*Tidewater dans le Studio Vulkan, le 30 décembre 2026. La hiérarchie de scène et les outils flottants laissent la carte au premier plan.*

</div>

Nous avons construit **un moteur de jeu de rôle en Rust** et développé son éditeur 3D, **le Studio**, en parallèle.
L’idée est de pouvoir créer un monde, y jouer et le retoucher avec les mêmes outils, puis distribuer le jeu avec **son propre lanceur**.

Dans le Studio, vous pouvez façonner une carte, placer des décors, écrire un dialogue et définir les étapes d’une quête.
Lancez une partie pour essayer la rencontre, puis revenez à la carte pour la corriger.
Le jeu s’exécute dans une fenêtre séparée et le Studio conserve votre espace de travail.

## Avancement

**Au 29 décembre 2026**, le parcours de création et d’export a été validé localement sous Windows.
Deux chantiers sont ouverts en parallèle, le jeu coopératif et les interfaces de jeu.

| Étape | Où en sommes-nous ? |
|---|---|
| **Fondations et création · Gates C à 6** | Étapes closes dans leurs périmètres respectifs. Le Studio permet d’éditer le monde et les règles RPG. Les essais couvrent notamment les dialogues, les quêtes, le combat, la sauvegarde, les modules et les commandes accessibles aux assistants IA. |
| **Distribution · Gate 7** | Le jeu de référence *Le Grand Plateau* a été exporté, installé et repris depuis son lanceur sur le poste Windows de développement. Les essais sur Windows vierge et Linux restent à faire. [Bilan de l’export](docs/evidence/gate7/GATE7_CLOSURE_20261118.md) |
| **Coopération · Gate 8** | Un invité a rejoint une partie de *Tidewater* depuis un second PC du réseau local et a retrouvé sa place après reconnexion. Il reste à mesurer la latence à l’écran et à tester deux accès Internet distincts. [Suivi des essais](docs/evidence/gate8/GATE8_PROGRESS_20261118.md) |
| **Interfaces de jeu · Gate 8 bis** | Chantier ouvert le 28 décembre. Les 34 interfaces prévues pour *Tidewater* couvrent notamment la création du personnage, l’artisanat et la gestion du groupe. L’objectif est de rendre leurs fonctions configurables dans le Studio pour d’autres jeux. |

**Les prochaines étapes** sont planifiées. Nous voulons recréer *Tidewater* entièrement dans le Studio (Gate 9),
améliorer la création 3D, l’animation et le rendu (Gate 10), puis donner aux habitants des mondes une vie autonome (Gate 11).

[Consulter la feuille de route](docs/planning/MIGRATION_ROADMAP.md) · [Voir le projet sur le site officiel](https://karenax.net/openrpgforge/)

[![Tidewater dans le moteur, avec sa plage, son village côtier et ses reliefs](https://karenax.net/openrpgforge/assets/captures/plage-preview.webp)](https://karenax.net/openrpgforge/#studio)

*Tidewater dans le moteur, le 19 octobre 2026. Les contenus de démonstration conservent leurs propres licences.*

## Architecture

Le Studio et le jeu partagent le même moteur. Chaque projet apporte ses cartes, ses règles, ses ressources
et l’identité visuelle de son lanceur. Un jeu indépendant peut ainsi fonctionner sans les contenus de *Tidewater* ou d’*Aube*.

| Composant | Rôle |
|---|---|
| [Studio](apps/forge_studio/README.md) | L’éditeur utilise **Tauri 2 et Leptos**. Il permet de créer le projet, de modifier les contenus, de tester une partie et de préparer l’export. |
| **Commandes et données** | Le Studio, la ligne de commande et les assistants IA passent par les mêmes commandes de validation et d’édition. Des documents **JSON versionnés** conservent le monde et les règles du jeu. |
| [Moteur et jeu natif](apps/forge_runtime/README.md) | Le moteur **Rust** s’appuie sur **Bevy** pour organiser la simulation et le rendu, et sur **Rapier 3D** pour la physique. Le rendu natif utilise **Vulkan via wgpu**, avec des shaders écrits en **WGSL**. |
| [Export et lanceur](apps/forge_launcher/README.md) | L’export rassemble le jeu et ses contenus. Le joueur installe, lance et reprend sa partie depuis le lanceur du jeu, sans avoir à installer le Studio. |

Par exemple, quand vous déplacez un décor, le projet enregistre sa position dans la carte.
À l’ouverture de la zone, le moteur utilise cette position pour afficher le modèle et placer ses collisions.
L’auteur peut donc rouvrir et modifier la carte sans dépendre de l’état d’une partie en cours.

La création doit rester **possible sans IA**. L’objectif de l’assistance est de pouvoir décrire une scène,
la générer, la retoucher à la main et conserver ces retouches lors des générations suivantes.

## Rejoindre la Forge

**Vous pouvez contribuer à la prochaine étape.** Pas besoin de travailler sur tout
le moteur pour rendre le projet meilleur.

- **Développement** : Rust, rendu, outils d’édition, formats, tests et ergonomie du Studio.
- **Création** : retours d’usage, conception de règles, documentation et exemples originaux.
- **Art et technique** : modèles, matériaux, animation et préparation d’assets dont les droits permettent la contribution.
- **Tests** : reproductions de bugs, parcours de création et retours précis sur votre configuration.

Pour commencer, consultez les [issues](https://github.com/Karenax/OpenRPG_Forge/issues),
ouvrez un sujet concret ou proposez une amélioration ciblée. Le [guide de reprise](docs/HANDOFF.md)
explique comment travailler avec les sources ; les [règles de contribution](AGENTS.md)
précisent l’architecture, les validations et les limites à respecter.
Le code original de Forge est sous [licence MIT](LICENSE.md). Les assets tiers et privés
conservent leurs licences et leurs conditions de réutilisation.

**Une étoile aide à faire découvrir le projet. Un retour concret aide à le construire.**

---

## Reprendre le développement

Commencer par le **[guide de reprise hors Codex](docs/HANDOFF.md)**. Il décrit
les prérequis, les procédures de compilation et validation, les données hors Git,
le lancement du poste actuel et le travail local à préserver.

Le développement ne nécessite ni Codex ni OpenViking. Un clone contient les
sources versionnées ; les cartes privées, le Vault, certains assets et les
preuves locales doivent être restaurés séparément pour reproduire leur parcours.
Les chemins du poste du propriétaire ne sont pas des valeurs universelles.

Documents de référence :

- [PROJECT_CONTEXT.md](PROJECT_CONTEXT.md) : vision et état canonique.
- [AGENTS.md](AGENTS.md) : architecture et règles de contribution.
- [Décisions d'architecture](docs/ADR) : choix et dérogations explicites.
- [Roadmap](docs/planning/MIGRATION_ROADMAP.md) : critères et progression.
- [Studio](apps/forge_studio/README.md) : parcours et détails du sous-système.
- [Livraison Windows](scripts/delivery/README.md) : reconstruction et reçus.

## Historique

La réécriture Rust a commencé le 30 août 2026 sur une branche orpheline.
L'ancien projet C#/Godot est une référence historique, identifiée notamment par
le commit `a7f4a3f5dd0eeff1dc060ea1237b1d7d650b7ca0`. Il ne constitue pas une
dépendance d'exécution du produit Rust. Toute reprise suit la
[matrice historique](docs/migration/LEGACY_REUSE_MATRIX.md).

Cadle sert de référence de techniques selon les ADR et leurs contraintes de
licence. Forge doit compiler et fonctionner sans son clone ; aucun asset Cadle
n'est publié dans le produit.
