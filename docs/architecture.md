# Architecture

```text
crates/core      scan, catalog, policy, plans, quarantine, duplicates, organizer
crates/advisor   local model and external providers
crates/app       everything the window can ask for, without UI code
crates/helper    privileged operations, a minimal binary
crates/cli       fileforge scan | explain | cleanup | plan | apply | restore
crates/xtask     verify, train, release-check
apps/desktop     Tauri 2 shell and Svelte 5 window
catalog/         cleanup rules in TOML
```

Every change follows one path:

```text
Scan -> Finding -> Policy -> Advisor -> Plan -> confirmation -> Apply -> Journal
```

`core` depends on neither Tauri nor the network. The window calls one command, `call(method, params)`, served by `crates/app`.
