# Development

## Setup

The desktop build targets Windows 11 x64. Install the following tools and reopen the terminal so it picks up PATH changes.

| Tool | Requirement |
| --- | --- |
| Node.js and npm | Node.js 22.12 or newer. CI uses Node 24. |
| Rust and Cargo | Stable Rust with the `x86_64-pc-windows-msvc` host. |
| Microsoft C++ Build Tools | Visual Studio Build Tools 2022 or newer with **Desktop development with C++**, the MSVC x64 compiler and linker, and a Windows SDK. |
| Windows PowerShell | The build scripts use `powershell.exe` (Windows PowerShell 5.1). |
| WebView2 Runtime | Evergreen WebView2 is required at runtime, including in development mode. |

[Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows) · [Rust MSVC setup](https://rust-lang.github.io/rustup/installation/windows-msvc.html) · [WebView2 download](https://developer.microsoft.com/en-us/microsoft-edge/webview2/#download-section)

Run these commands from the repository root.

```powershell
npm ci --ignore-scripts --no-audit
npm run tauri dev
```

Development mode uses Cargo on PATH and starts Vite on port 1420. The dependency install uses the committed lockfile. The Codex CLI and provider credentials are only needed for the corresponding analysis workflows. [AI providers](../README.md#ai-providers)

## Standalone builds

Close any running Wardlight instance before rebuilding its executable.

| Command | Executable in the default Cargo target directory |
| --- | --- |
| `npm run build:desktop` | `target/debug/wardlight-desktop.exe` |
| `npm run build:release` | `target/release/wardlight-desktop.exe` |

Both commands build the frontend and embed it in an unsigned Tauri executable. The optimized build uses the same inputs with the Cargo Release profile. Both executables use the installed Evergreen WebView2 Runtime.

## CI workflows

| Workflow | Scope | Trigger |
| --- | --- | --- |
| [Validate](../../../actions/workflows/validate.yml) | Frontend type checks, localization, and browser fixtures or Rust core tests on Linux | Manual, with `frontend`, `core`, and `all` scopes |
| [Build Windows app](../../../actions/workflows/build-windows.yml) | Debug executable and native integration tests | Manual |
| [Build Windows Release app](../../../actions/workflows/build-windows-release.yml) | Optimized executable, resource checks, and native and provider integration tests | Manual |
| [Scan committed secrets](../../../actions/workflows/secret-scan.yml) | Full-history Gitleaks scan | Push to `main`, pull request, or manual |
| [Audit JavaScript dependencies](../../../actions/workflows/npm-audit.yml) | Known npm advisories | Weekly or manual |
| [Audit Rust dependencies](../../../actions/workflows/rust-audit.yml) | Known Rust advisories, licenses, and sources | Weekly or manual |

Manual workflows are available from **Actions → Run workflow**. The Windows builds upload an executable artifact to the run summary for three days.

The browser fixtures use synthetic responses and an installed Chromium browser. Rust integration tests use synthetic repositories, loopback HTTP fixtures, a fake Codex CLI, and synthetic credential entries. [Development checks](../AGENTS.md) · [Security checks](../SECURITY.md#when-to-run-checks)
