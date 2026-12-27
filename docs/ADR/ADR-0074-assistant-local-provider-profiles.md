# ADR-0074 — Profils locaux de fournisseur de l’assistant

Statut : accepté par le propriétaire le 27 décembre 2026 pour IA-15 ; qualification du parcours à établir séparément.

## Décision

La configuration `assistant` v1 reste lisible et constitue le profil initial. Un inventaire facultatif `forge-studio.assistant-profiles.json`, voisin de l’exécutable Studio, déclare des profils v1 complets : nom, destination, modèle, API, limites et nom éventuel d’une variable native contenant la clé. Cet inventaire est modifié côté natif, hors WebView. Il ne contient pas la valeur de la clé. Chaque profil déclare sa propre référence ; un nouveau fournisseur n’hérite pas implicitement de celle d’un autre.

Le Studio ne transmet au natif qu’un identifiant et la révision opaque de la liste affichée. Le natif résout la destination et la référence de clé dans l’inventaire et les profils conservés, puis vérifie que la liste n’a pas changé avant le test. La découverte explicite contacte uniquement le fournisseur choisi, sans données de carte, avec redirection interdite. La réponse de liste ne contient ni clé ni nom de variable de clé. Le test et l’enregistrement sont deux actions distinctes : le test ne modifie aucun profil. L’enregistrement est conditionné au même profil testé et aux mêmes entrées d’inventaire et de stockage.

Le profil actif et les profils précédents sont conservés dans le stockage natif versionné de l’espace auteur, `.forge/assistant-profiles`, via `DocumentStore` : fichier temporaire complet, remplacement et contrôle de révision. Une écriture interrompue ne remplace pas le fichier enregistré et peut être écartée explicitement via la récupération du stockage ; aucune promotion automatique. Les noms existants ne sont pas redéfinis : un nouveau nom conserve les anciens réglages. Le Studio charge la sélection au redémarrage ; les opérations de la session en cours continuent avec leur coordinateur précédent. La surcharge `FORGE_ASSISTANT_CONFIGURATION` garde sa priorité et bloque le changement par profil.

## Limites et vérifications

Les clés restent dans l’environnement natif et ne figurent ni dans les profils, ni dans les réponses à la WebView. Une clé est transmise au fournisseur correspondant lors d’un test ou d’une génération explicitement demandés ; les conditions de communication du fournisseur s’appliquent. Le stockage protège contre les écritures concurrentes coopérantes et les révisions périmées, sans prétendre empêcher un processus hostile de remplacer les chemins simultanément. `DocumentStore` ne garantit pas la persistance du répertoire après panne électrique sur tous les systèmes de fichiers.

Les tests ciblés doivent couvrir import v1, refus, interruption, relecture et reprise, destination et référence injectées, profil inconnu, inventaire changé entre affichage, test et activation, et absence de clé dans les réponses. Le parcours UI, l’exécution native, le rejeu indépendant et l’examen visuel restent distincts de cette décision ; ils ne sont pas attestés par cet ADR.

## Complément — formulaire local guidé

Le Studio peut proposer un profil sans clé pour un serveur sur une adresse IP de boucle locale littérale. Les champs saisis sont validés côté natif ; la WebView ne peut fournir aucune référence de secret à ce parcours. Les profils avec clé restent issus de la configuration native approuvée. Le test précède toujours l’activation et reste lié à la révision affichée et au candidat exact. Les anciennes configurations sont conservées. Ce complément ne qualifie pas le parcours visuel ni les fournisseurs distants.
