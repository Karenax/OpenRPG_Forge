# ADR-0094 — Essais locaux du lanceur sur la Radeon

28 décembre 2026 · Complément du 31 décembre pour le démarrage du Studio Windows et l’essai du kit privé.

## Besoin

Le poste dispose de plusieurs cartes. La RTX 4080 reste au service d’IA pendant les essais de Forge. Le service de livraison efface l’environnement avant de créer le processus du jeu. Demander la Radeon au seul processus parent ne suffit donc pas. Le Studio, le lanceur et le jeu matérialisent chacun leur propre choix de carte.

## Décision

Le lanceur technique existant et son service de livraison disposent de la fonctionnalité Cargo facultative `qualification-radeon`. Elle implique le profil autonome. Sur Windows, il faut en plus l’argument explicite `--qualification-radeon <high,low>`, une installation et une identité de jeu. Aucun choix n’est activé par héritage d’une variable. La première entrée joueur, une autre installation, une autre identité ou un profil hors des données temporaires du checkout sont refusés. La commande de qualification n’accepte aucun argument libre de navigateur ou de processus enfant.

Le [sélecteur de test](../../scripts/Get-ForgeTestAdapter.ps1) recherche l’adaptateur matériel AMD 1002:747e et son LUID du démarrage courant. WebView2 reçoit ce LUID pour la fenêtre de qualification. Le jeu reste lancé par le même service, avec le même verrou, la même vérification des paquets et le même plan de démarrage. Après le nettoyage de l’environnement du jeu, le service de qualification fixe le moteur Vulkan, le nom de la Radeon RX 7800 XT, le refus de l’adaptateur de secours et le filtre de pilotes AMD. Aucun réglage Windows, jeu d’utilisateur ou service d’IA n’est modifié.

Les étapes de construction du lanceur et d’assemblage du kit exigent toutes deux le choix explicite. Le marqueur du binaire doit concorder avec ce choix. Le kit ainsi obtenu reste privé et ne peut pas être promu en distribution.

## Extension au démarrage du Studio le 31 décembre 2026

Sous Windows, le CLI compilé avec `qualification-radeon` accepte aussi `launch ROOT editor --qualification-radeon HIGH,LOW`. La racine doit être `.build/tmp/<lot>/studio` et le profil auteur voisin `user`. Le sélecteur du poste fournit le LUID à chaque démarrage. Le CLI contrôle sa forme numérique, le type du produit et les chemins. La sélection matérielle effective reste à vérifier pendant l’essai.

La commande conserve la vérification des paquets, le verrou de livraison, le nettoyage des variables héritées et les journaux de l’entrée ordinaire. Juste avant de créer le processus, elle fixe un profil WebView distinct, la sélection de l’adaptateur et le filtre Vulkan. Elle ne demande aucun port de débogage. La CLI de distribution et le manifeste v3 restent inchangés. Cette extension ne prouve pas le choix automatique du GPU sans option.

## Contrôles et limites

- Avant l’essai, vérifier l’unicité de la carte, le chargeur Vulkan, le manifeste et le pilote, les identités des exécutables et la racine isolée. Avec les paramètres du jeu, la liste Vulkan doit contenir exactement la Radeon attendue. Suspendre l’essai si le résultat est ambigu.
- Pendant l’essai, suivre l’arbre de processus créé et l’activité de ses moteurs GPU. Contrôler dans le nouveau journal du jeu le nom, les identifiants PCI, le type et le moteur de rendu. Consigner séparément les résultats de la WebView, du jeu, du rendu et de la présentation. Le LUID demandé ou un journal de création du périphérique ne suffit pas à démontrer une activité graphique exclusive.
- Conserver les refus et les limites de mesure. Une modification du pilote entre le contrôle et la création du périphérique invalide l’essai. Arrêter uniquement les processus du lot et confirmer leur fin.

Le retour au binaire normal consiste à reconstruire le profil autonome sans cette fonctionnalité et à réassembler le kit standard. Aucun profil de joueur ni format persistant n’a besoin d’être migré.

## Essai de la commande standard du Studio

Le CLI standard de la version privée 1.2.14 reçoit seulement `launch ROOT editor`. Le manifeste v3 retire toujours les variables `WEBVIEW2_*`. Pour sélectionner la Radeon sur le poste partagé, le processus d’essai du Studio reçoit le LUID courant dans `FORGE_STUDIO_TEST_LUID`. Cette option exige un répertoire `FORGE_WEBVIEW_DATA_ROOT` existant, strictement sous le dossier canonique `.build/tmp` de la machine de compilation. Un identifiant nul, non canonique ou enrichi d’un argument de navigateur provoque un refus.

La fenêtre principale, l’atelier détaché et la vue Vulkan construisent l’argument WebView2 à partir des deux entiers vérifiés. En l’absence du sélecteur le Studio conserve son choix ordinaire. Le jeu et son lanceur gardent les contraintes privées ci-dessus. L’essai couvre la commande et l’installation standard du Studio avec un profil isolé. Le choix automatique du pilote et le profil utilisateur ordinaire ne sont pas qualifiés par cette mesure.
