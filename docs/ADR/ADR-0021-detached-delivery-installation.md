# ADR-0021 — Applications installables et livraison séparée des assets

Date : 8 octobre 2026
Statut : implémentation préparatoire autorisée par le propriétaire
Portée : demande « système installable complet, launcher / éditeur / jeu, assets séparés ».

## Décision

Préparer un système Windows x64 natif, installé par utilisateur, avec trois familles de
packages : applications, modules authorés et assets. Le launcher/installer Tauri appelle
les mêmes commandes Rust `forge_delivery` que le CLI et le futur client. Le Studio existant
reste Tauri/Leptos ; le jeu existant reste Bevy natif. Aucun changement de moteur ou de
représentation canonique, ni port depuis la ligne historique C#/Godot.

Le transport `.forgepack` v1 est distinct du futur contrat sémantique `.orpmod` v2.
Il transporte les archives d'auteur existantes sans les convertir en un second modèle.
La préparation de l'installable ne constitue ni l'ouverture ni la clôture automatique d'une gate.

## Contrats

- Index JSON relatif : ID, version, plateforme, type, droits, taille, hash d'archive et de manifeste.
- Manifestes bornés, chemins portables, inventaire fermé de fichiers, tailles et SHA-256.
- Gros payloads lus/écrits par flux ; pas de dépendance Python/Cargo/Node chez le client.
- Packages immuables installés sous `packages/<id>/<manifest_sha256>`.
- Une tête `installation.json` référence applications et packs compatibles.
- `Prepare` est en lecture seule ; `Apply` refuse une tête périmée ou un package modifié.
- Command ID, révision de base, résultat, audit et snapshot précédent pour rollback.
- Verrou système partagé entre processus, libéré automatiquement si un processus s'arrête.
- La publication de la tête est atomique, après contrôle de tous les fichiers.
- Les reprises réutilisent les packages terminés et utilisent des chemins de staging propres à
  chaque tentative. Les fragments interrompus sont conservés pour diagnostic, jamais activés.

Les projets utilisateur et les sauvegardes sont distincts des packages. L'installation copie
une seed d'auteur une fois ; une mise à jour ne réécrit jamais un workspace existant.
Le répertoire utilisateur figure dans le plan approuvé et dans la tête d'installation.
Un changement des données du module nécessite une nouvelle révision, pas l'effacement des retouches.

## Launcher et futur client

Le launcher offre installation avec aperçu, jeu, éditeur, vérification et retour à la version
précédente. Les arguments/env des exécutables sont déclarés dans le produit ; ils ne sont
jamais évalués par un shell. Les identités de modules et recettes de lancement restent des
données de livraison. Seul le package applications peut déclarer des points d'entrée.
Les extensions usuelles de programmes natifs et scripts d'installation sont refusées dans
les assets ; ce filtre n'est pas une analyse antivirus ni une détection de contenu déguisé.

Le futur client télécharge les fichiers référencés par l'index, vérifie leurs hashes puis
appelle `Prepare`/`Apply`. Les packs inchangés sont réutilisables entre mises à jour ; les
applications peuvent être distribuées sans renvoyer la bibliothèque. Les hashes servent
à l'intégrité : ils ne remplacent pas l'authentification de l'origine. Signature du catalogue,
signature Authenticode, hébergement et mise à jour réseau restent à qualifier avant release.

**Décision propriétaire du 2 décembre 2026.** Le propriétaire retire le chantier de signature
et d’horodatage de la livraison Forge et accepte le risque de substitution identifié par
les constats H1 et H2. Les preuves de livraison portent sur les contrôles d’intégrité en place.
L’hébergement et la mise à jour réseau conservent leur qualification propre.

## Assets

Conserver la structure `normalized`, `metadata`, `licenses`, `animation` du Vault actif,
les IDs, profils par type, sources, transformations et droits existants. Les archives
`originals` sont inventoriées séparément comme sources ; cache, logs, inbox et quarantaine
ne deviennent pas une bibliothèque client. Aucun nouveau profil spatial artificiel.

L'export complet est privé/local par défaut. L'assemblage d'un pack n'autorise pas sa
redistribution publique. Aucun téléversement ou modification du Vault par ces outils.

## Qualification

Vérifier chemins malveillants, fichiers supplémentaires, tailles, corruption, plans périmés,
verrou concurrent, interruption/reprise, retry idempotent, upgrade/rollback, retouches et seed,
installation déplacée, démarrage du launcher/éditeur/jeu et absence de dépendance au repo.
Garder distincts build, tests installer, essais visuels, critères RPG Gate 3 et release.
Le jeu natif existant est une promenade Tidewater ; sa présence dans le package ne qualifie
pas l'aventure RPG jouée dans Studio. ADR-0006 a expiré pour la préparation de distribution :
les contrôles distants requis sur le candidat exact restent obligatoires avant qualification.


## Addendum du 2 novembre 2026 — parcours par jeu (Gate 7)

La décision historique ci-dessus reste le contexte de l'installable existant. La
cible produit est désormais : **Éditeur Forge → export autonome avec launcher propre
au jeu → jeu**. Le projet auteur demeure la source de vérité ; l'identité, les
contenus admis, la présentation et le point d'entrée livrés en sont des dérivations
validées. Aube et Tidewater restent des références, jamais des dépendances imposées
à un autre jeu. `forge_delivery` et le CLI conservent leur rôle de services communs.

Les fonctions d'auteur du Hub doivent être reprises par le Studio ; les opérations
joueur conservées rejoignent le launcher du jeu et les services de livraison. Le Hub
actuel et les installations restent en place tant que les parcours transférés et la
migration sans perte n'ont pas été prouvés. Préserver projets, sauvegardes, licences,
état de livraison et préférences ; qualifier Windows et Linux, y compris deux jeux
indépendants et l'installation sur OS propre. La portée, les consommateurs et les
preuves à rejouer sont inventoriés dans la campagne centrale Gate 7 :
`editor-launcher-d1-inventory-001.md`. Cet addendum ne vaut ni transfert effectif,
ni nouvelle preuve de fonctionnement, ni clôture de Gate 7.
