# Dependency decisions

Direct dependencies use exact versions. `package-lock.json` and `Cargo.lock` pin transitive resolution. [Dependency checks](SECURITY.md#when-to-run-checks)

| Layer | Dependencies | Purpose |
| --- | --- | --- |
| UI | React, React DOM | Presentation and interaction |
| Frontend tooling | TypeScript, Vite, React plugin, React type declarations | Type checking and bundling |
| Desktop | Tauri, Tauri build/CLI/API, native dialog plugin | Native shell and folder picker |
| Git | git2 with vendored libgit2, network features disabled | Read committed objects without a Git CLI |
| Data | serde, serde_json, sha2, uuid, tempfile | Validated JSON, identifiers, cache keys, atomic storage |
| Provider | reqwest, tokio, url | Bounded HTTPS requests and native Codex subprocess I/O/cancellation; OS certificate trust and enterprise proxy support |
| Credentials | keyring v1 interface | Windows Credential Manager, macOS Keychain, Linux Secret Service |

The feature map uses React and SVG. The Rust core is independent of Tauri and the operating system credential store.

Codex CLI is a separately installed provider (0.147.0 or a compatible newer version). It uses ChatGPT authentication. The optional API provider uses its own credentials. [Provider setup](README.md#ai-providers)
