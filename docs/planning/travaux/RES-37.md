# RES-37 · Étudier une reformulation facultative d’un indice autorisé

Niveau 4 · RES.3 Conditions réelles · [Index](../TRAVAUX_FORGE.md#res) · [Action](../ACTIONS_FORGE.md#res) · [Stratégie](../STRATEGIE_FORGE.md#res)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Étude autorisée en simulation. Conserver le texte local et la maîtrise par l’hôte, sans activation de service.

**Résultat à obtenir** — L’hôte contrôle le service, le joueur conserve le texte local et la sauvegarde ne dépend pas de la réponse.

## Contexte et prérequis

Deux clients installés sur un même ordinateur ont partagé une partie locale. Les essais ont aussi porté sur la reconnexion et les transferts entre zones. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [RES-34](RES-34.md) — Le texte local reste disponible, les réponses périmées disparaissent et la simulation ne les attend jamais.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE8_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE8_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [apps/forge_runtime/src/narrative_provider.rs](../../../apps/forge_runtime/src/narrative_provider.rs)
- [apps/forge_runtime/src/module_game/cooperative/client/story.rs](../../../apps/forge_runtime/src/module_game/cooperative/client/story.rs)
- [crates/forge_gameplay/src/narrative_conditions.rs](../../../crates/forge_gameplay/src/narrative_conditions.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests/narrative.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests/narrative.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Délimiter l’indice déjà autorisé, les données transmissibles et le contrôle de l’hôte. Séparer la reformulation temporaire des effets de dialogue et des faits sauvegardés.
2. **Essai de référence.** Comparer texte local, réponse simulée valide et réponse tardive après changement de personnage. Relancer la partie sans service.
3. **Contre-épreuve.** Un ajout de fait secret ou une intention non prévue est refusé. Le dialogue de l’auteur reste accessible.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

La coopération privée et la simulation doivent fonctionner lorsque le fournisseur ne répond pas. Séparer test d’isolation temporelle et activation d’une fonction narrative. Conserver les secrets de l’hôte hors du client et du rapport.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/narrative_contract.rs](../../../crates/forge_gameplay/tests/narrative_contract.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test narrative_contract
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Coopération et serveur.
