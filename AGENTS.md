# Pico Ledger agent instructions

Read [the project memory index](memory/INDEX.md) at the start of each task, then read the entries relevant to the work. Verify branch-sensitive facts against the current checkout.

Before finishing each task, update project memory with any lasting project facts, requirements, decisions and their rationale, changed verification steps, or open follow-ups learned during the task. Include these updates with the related code or documentation changes. Update the index when an entry is added, moved, or removed. When the task changes no lasting project information, leave the memory as it is.

Keep memory concise and link to source code or canonical documentation. Keep credentials, private keys, real recovery words, and personal data out of project memory.

## Organisation du travail

Pour les tâches qui bénéficient d'une revue ou d'un travail indépendant,
utilise des agents enfants.

Réutilise les agents existants lorsque leur domaine correspond à la tâche.
Crée un nouvel agent uniquement lorsqu'un sujet mérite un suivi distinct.

- firmware : Rust embarqué, matériel et intégration sur le Pico.
- review : revue des changements, régressions et sécurité.
- ui : interface et animations sur l'écran.

Donne à chaque agent une mission précise et le contexte nécessaire.
Demande à l'agent review de relire les changements importants.

Pour des modifications parallèles, utilise des Git worktrees distincts.
Dans le compte rendu, indique quels agents ont participé et leurs conclusions.

## Choix des modèles et délégation

Avant de déléguer, évalue la complexité de la tâche.

- Pour une recherche ou un résumé simple, privilégie un modèle rapide
  avec un effort faible, si disponible.
- Pour le développement et les tests courants, utilise le modèle
  principal avec un effort moyen.
- Pour une analyse complexe, une revue de sécurité ou un débogage
  difficile, utilise un modèle adapté et un effort élevé si disponible.

Réutilise les agents existants et adapte leur modèle ou leur effort
lorsqu'ils sont au repos. Utilise uniquement les modèles disponibles
auprès des fournisseurs déjà configurés.

Dans le résultat, indique les agents utilisés, leurs modèles et leurs
efforts de raisonnement. Si un changement de modèle échoue, indique-le
et poursuis avec le modèle disponible.
