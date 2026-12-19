# AI and skills

## Policy

The final level is always the most cautious of the policy, the local model and the external provider. AI can explain, ask for review or untick. It cannot unprotect, turn Review into Safe, or create paths, commands or actions.

## Local advisor

A small classifier inside the app. Data, results and limits are in the [model card](MODEL_CARD.md). `cargo xtask train` rebuilds it from `crates/advisor/dataset.toml`.

## External AI

Off by default. Choose Anthropic or an OpenAI compatible server, its address, model and key. The key is kept in the system keychain, one per server. Addresses must use https, or http on your own computer.

The request holds, per finding: a temporary id, an anonymized path, whether it is a folder, its size and date. You see it before it is sent. An answer with an unknown id or an unexpected format is discarded whole.

## Skills

A skill is a `SKILL.md` file with a name, a description and instructions. Three are included: `system-caches`, `developer-artifacts` and `personal-files`. Import others from a folder in Settings. A skill is only text added to the instructions: it runs nothing, opens nothing and grants nothing.
