# SIM-32 · Contrôler déplacement, portée et contacts côté serveur

Niveau 4 · Coopération privée · N05 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sim)

**Résultat à obtenir** — Une valeur incohérente de vitesse, quantité ou dégâts ne modifie pas le résultat autorisé.

## Entrées à obtenir avant exécution

- [RES-12](RES-12.md) · Le choix tient compte de la latence, du coût de maintenance et d’une interaction partagée.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/mod.rs](../../../apps/forge_runtime/src/module_game/cooperative/mod.rs)
- [apps/forge_runtime/src/module_game/cooperative/motion.rs](../../../apps/forge_runtime/src/module_game/cooperative/motion.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/server.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Relire apply_motion_input, apply_reliable_input, reachable_areas et line_of_sight. Séparer données fournies par le client et valeurs dérivées des règles. Tester les bornes par entrées synthétiques dans les tests locaux.
2. **Essai de référence.** Comparer à la limite autorisée puis juste au-delà la vitesse, la portée et le contact avec obstacle. Vérifier les valeurs de dégâts et de quantité recalculées depuis le module.
3. **Contre-épreuve.** Soumettre un mouvement invalide au décodeur de test et une action hors de portée. Si le protocole ne transporte pas la valeur, démontrer son calcul local au serveur. Aucun changement durable non autorisé.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib rejects_invalid_analog_values_and_flag
```

## Remise et reprise

**Preuve spécifique** — Matrice entrée, valeur autorisée, réponse, position, coût et quantité réellement observés des deux côtés.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SIM-32/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SIM-33](SIM-33.md).
