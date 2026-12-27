# RES-26 · Rejouer invitations courtes, codes choisis et anciennes adresses

Niveau 4 · Coopération privée · N01 N09 N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Une adresse remplacée ne donne plus accès et une ancienne invitation encore valide reste lisible.

## Entrées à obtenir avant exécution

- [RES-22](RES-22.md) · Une invitation expirée ou révoquée échoue et le joueur autorisé peut revenir en cours de partie.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_launcher/src/cooperative/invitation.rs](../../../apps/forge_launcher/src/cooperative/invitation.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [tools/forge_delivery/src/cooperative_status/invitations.rs](../../../tools/forge_delivery/src/cooperative_status/invitations.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_launcher/src/cooperative/invitation.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Revoir encode, decode, parse_invitation et le remplacement d’une seule place. Utiliser exclusivement des secrets fictifs générés pour l’essai. Conserver les formats historiques lisibles.
2. **Essai de référence.** Rejouer une adresse courte avec code vide, espaces, accents et signes puis une invitation historique valide. Rouvrir le lanceur et vérifier la place à laquelle chaque format donne accès.
3. **Contre-épreuve.** Renouveler une place sans changer le code de partie. Vérifier que l’adresse précédente échoue, que la nouvelle fonctionne et que les autres places restent inchangées.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path apps/forge_launcher/Cargo.toml --bin forge-launcher-prototype short_address_preserves_the_chosen_code_and_the_rotated_seat
```

**Interface.** Sur les surfaces affectées, contrôler clavier, focus, refus et reprise à 1920 × 1080, 2560 × 1440 et 3840 × 2160. Inspecter les captures et relever les limites. Suivre la [matrice UX](../../tooling/UX_UI_SYSTEM.md) et les compétences indiquées dans AGENTS.md avant toute édition visuelle.

## Remise et reprise

**Preuve spécifique** — Matrice format, catégorie du code, génération, place et résultat, sans adresse, clé ni code réel.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-26/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-36](RES-36.md).
