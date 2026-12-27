# ADR-0085 — Correction locale bornée d’une condition de quête

**Statut** — décision autorisée le 27 décembre 2026 ; candidat en cours de qualification. Ne clôture ni IA-32 ni IA-35.

## Décision

L’auteur peut sélectionner un prédicat d’état d’une solution de quête dont la condition exclut l’état « En cours ». La sélection précise la quête, la solution et le chemin du prédicat ; elle est liée à la révision de la carte. Le personnage donneur doit se trouver dans la région autorisée. Une réparation de ce type ne peut pas être combinée à d’autres permissions ou opérations dans le même plan.

La proposition remplace uniquement l’état contradictoire du prédicat sélectionné par « En cours ». Le compilateur vérifie que la solution n’est plus contradictoire pour cet état ; sinon il refuse sans proposer de mutation. Le diff est borné au chemin exact du champ et passe par la revue, l’empreinte d’approbation et la commande auteur existantes. Aucune quête entière ni réplique n’est remplacée. Le champ absent de la sélection est omis lors de la sérialisation pour conserver les anciens contextes.

La même proposition peut être préparée localement sans fournisseur. Elle reste un aperçu jusqu’au choix explicite de l’auteur ; l’application, l’audit, l’annulation et la sauvegarde utilisent les services communs. Un fournisseur ne reçoit que la sélection et son contexte borné après le consentement d’envoi existant.

Un contrôle local en lecture seule signale une double fin de quête dans un choix, une destination de passage absente, une porte source absente, ou une porte hors de portée depuis la position de départ authorée. Il indique si les passages ont été examinés. Ce contrôle ne teste ni collision ni chemin physique, ne modifie rien et n’affirme pas que la porte est inaccessible pendant le jeu.

## Limites de qualification

Le candidat couvre les contradictions d’état de quête d’une solution, pas tous les prédicats ou blocages possibles. Les projets déjà refusés au chargement pour liens invalides ne sont pas nécessairement inspectables par l’écran courant. Le rejeu Studio, la comparaison des usages, les trois cas sur un export, le franchissement physique, la revue visuelle et le contrôle indépendant restent nécessaires. Aucun fournisseur réel n’est contacté par le contrôle local.
