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
