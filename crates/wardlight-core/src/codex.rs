//! Subscription-backed Codex execution. Authentication stays entirely with Codex.
use crate::{analysis, model::*, provider::{AiProvider, ProviderFuture}};
use serde_json::Value;
use std::{env, io::Read, path::{Path, PathBuf}, process::{ExitStatus, Stdio}, time::Duration};
use tokio::{io::{AsyncRead, AsyncReadExt, AsyncWriteExt}, process::Command, sync::watch};

pub struct CodexCli;
const PROCESS_LIMIT: usize = 1_000_000;
const DEADLINE: Duration = Duration::from_secs(120);
const HOST_ENV: &[&str] = &[
    "PATH", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA", "PROGRAMFILES", "PROGRAMFILES(X86)",
    "SYSTEMROOT", "WINDIR", "SYSTEMDRIVE", "TEMP", "TMP", "TMPDIR", "CODEX_HOME",
    "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS",
    "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY", "SSL_CERT_FILE", "SSL_CERT_DIR", "CODEX_CA_CERTIFICATE",
];
const DISABLED_FEATURES: &[&str] = &[
    "shell_tool", "unified_exec", "shell_snapshot", "apps", "plugins", "remote_plugin",
    "hooks", "browser_use", "browser_use_external", "browser_use_full_cdp_access",
    "in_app_browser", "computer_use", "image_generation", "view_image", "multi_agent",
    "multi_agent_v2", "code_mode", "code_mode_host", "memories", "skill_search",
    "skill_mcp_dependency_install", "workspace_dependencies", "request_permissions_tool",
    "auth_elicitation", "tool_suggest", "deferred_executor", "current_time_reminder",
];

fn cli_error(message: &str) -> AppError { AppError::new("codex", message) }
fn missing() -> AppError { cli_error("Codex CLI was not found. Install the official Codex CLI, or select its native executable in Settings.") }

pub fn executable(configured: &str) -> Result<PathBuf> {
    if !configured.is_empty() {
        let path = Path::new(configured);
        if !path.is_absolute() || !native_executable(path) { return Err(missing()); }
        return path.canonicalize().map_err(|_| missing());
    }
    // Ignore relative PATH entries: a repository must never supply the program.
    for directory in env::split_paths(&env::var_os("PATH").unwrap_or_default()).filter(|p| p.is_absolute()) {
        let direct = directory.join(if cfg!(windows) { "codex.exe" } else { "codex" });
        if native_executable(&direct) { return direct.canonicalize().map_err(|_| missing()); }
        #[cfg(unix)] {
            // npm on Unix exposes a symlink to bin/codex.js. Resolve its native
            // package rather than launching a Node parent that could outlive cancellation.
            if let Ok(shim) = direct.canonicalize() {
                if shim.file_name().is_some_and(|name| name == "codex.js") {
                    if let Some(root) = shim.parent().and_then(Path::parent) {
                        let platform = if cfg!(target_os = "macos") { "darwin" } else { "linux" };
                        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
                        let target = match (platform, arch) { ("darwin", "arm64") => "aarch64-apple-darwin", ("darwin", _) => "x86_64-apple-darwin", (_, "arm64") => "aarch64-unknown-linux-musl", _ => "x86_64-unknown-linux-musl" };
                        for native in [root.join(format!("node_modules/@openai/codex-{platform}-{arch}/vendor/{target}/bin/codex")), root.join(format!("vendor/{target}/bin/codex"))] {
                            if native_executable(&native) { return native.canonicalize().map_err(|_| missing()); }
                        }
                    }
                }
            }
        }
        // npm's Windows shim is a script. Invoke the official native package
        // directly so no shell, Node runtime, or wrapper process is involved.
        #[cfg(windows)] {
            let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
            let target = if cfg!(target_arch = "aarch64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" };
            for package in [format!("node_modules/@openai/codex/node_modules/@openai/codex-win32-{arch}/vendor/{target}/bin/codex.exe"), format!("node_modules/@openai/codex/vendor/{target}/bin/codex.exe")] {
                let candidate = directory.join(package);
                if native_executable(&candidate) { return candidate.canonicalize().map_err(|_| missing()); }
            }
        }
    }
    Err(missing())
}

fn native_executable(path: &Path) -> bool {
    if !path.is_file() { return false; }
    let mut magic = [0u8; 4];
    if std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut magic)).is_err() { return false; }
    #[cfg(windows)] { magic[..2] == *b"MZ" && path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) }
    #[cfg(not(windows))] {
        use std::os::unix::fs::PermissionsExt;
        let native = magic == *b"\x7fELF" || matches!(magic, [0xfe, 0xed, 0xfa, 0xce | 0xcf] | [0xce | 0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe] | [0xbe, 0xba, 0xfe, 0xca]);
        native && path.metadata().is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
    }
}

fn command(executable: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(executable);
    command.current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // Preserve OS credential-store and enterprise TLS/proxy access, but no API
    // keys, access-token overrides, inherited agent tools, or endpoint overrides.
    command.env_clear();
    for (name, value) in env::vars_os() {
        if HOST_ENV.contains(&name.to_string_lossy().to_ascii_uppercase().as_str()) { command.env(name, value); }
    }
    #[cfg(windows)] { command.creation_flags(0x08000000); } // CREATE_NO_WINDOW
    command
}

struct Output { status: ExitStatus, stdout: Vec<u8>, stderr: Vec<u8> }

async fn bounded_read(reader: impl AsyncRead + Unpin, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take((limit + 1) as u64).read_to_end(&mut bytes).await.map_err(|_| cli_error("Codex output could not be read."))?;
    if bytes.len() > limit { return Err(AppError::new("limit", "Codex output exceeded the response size limit.")); }
    Ok(bytes)
}

async fn run(mut command: Command, input: &[u8], cancelled: &mut watch::Receiver<bool>, deadline: Duration) -> Result<Output> {
    if *cancelled.borrow() { return Err(crate::provider::cancel_error()); }
    let mut child = command.spawn().map_err(|_| cli_error("Codex could not start. Check the executable path and operating system permissions."))?;
    let mut stdin = child.stdin.take().ok_or_else(|| cli_error("Codex input is unavailable."))?;
    let stdout = child.stdout.take().ok_or_else(|| cli_error("Codex output is unavailable."))?;
    let stderr = child.stderr.take().ok_or_else(|| cli_error("Codex output is unavailable."))?;
    let operation = async {
        let write = async {
            // Repository material is sent over stdin only, never command arguments or files.
            let result = stdin.write_all(input).await;
            drop(stdin);
            result.map_err(|_| cli_error("Codex could not receive the analysis context."))
        };
        let wait = async { child.wait().await.map_err(|_| cli_error("Codex did not finish normally.")) };
        let (_, stdout, stderr, status) = tokio::try_join!(write, bounded_read(stdout, PROCESS_LIMIT), bounded_read(stderr, 64_000), wait)?;
        Ok(Output { status, stdout, stderr })
    };
    let result = tokio::select! {
        result = operation => result,
        _ = cancelled.changed() => Err(crate::provider::cancel_error()),
        _ = tokio::time::sleep(deadline) => Err(AppError::new("timeout", "Codex took too long. Try a smaller change.")),
    };
    if result.is_err() {
        let _ = child.start_kill();
        let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    }
    result
}

async fn probe(executable: &Path, cwd: &Path, cancelled: &mut watch::Receiver<bool>) -> Result<CodexStatus> {
    let mut version = command(executable, cwd); version.arg("--version");
    let version = run(version, b"", cancelled, Duration::from_secs(10)).await?;
    let version_text = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    if !version.status.success() || !version_text.starts_with("codex-cli ") || version_text.len() > 80 || version_text.chars().any(char::is_control) {
        return Err(cli_error("Select the native executable from an official Codex CLI installation."));
    }
    let mut help = command(executable, cwd); help.args(["exec", "--help"]);
    let help = run(help, b"", cancelled, Duration::from_secs(10)).await?;
    let help_succeeded = help.status.success();
    let help = String::from_utf8_lossy(&help.stdout);
    if !help_succeeded || !["--ignore-user-config", "--ignore-rules", "--ephemeral", "--output-schema", "--json", "--strict-config"].iter().all(|flag| help.contains(flag)) {
        return Err(cli_error("Update Codex CLI: this integration requires isolated configuration, ephemeral execution, and structured output support (0.147.0 or compatible newer release)."));
    }
    let mut login = command(executable, cwd); login.args(["--config", "cli_auth_credentials_store=\"auto\"", "login", "status"]);
    let login = run(login, b"", cancelled, Duration::from_secs(10)).await?;
    let authenticated = login.status.success() && [&login.stdout, &login.stderr].iter().any(|bytes| String::from_utf8_lossy(bytes).lines().any(|line| line.trim().eq_ignore_ascii_case("Logged in using ChatGPT")));
    Ok(CodexStatus {
        version: version_text, authenticated,
        message: if authenticated { "Ready · using your existing ChatGPT sign-in. Codex plan limits apply." } else { "Sign in to Codex CLI with ChatGPT first. API-key sign-ins are not used by this provider." }.into(),
    })
}

pub async fn status(config: &ProviderConfig) -> Result<CodexStatus> {
    crate::provider::validate_config(config)?;
    let executable = executable(&config.codex_path)?;
    let directory = tempfile::tempdir().map_err(|_| cli_error("A private Codex working folder could not be created."))?;
    let (_sender, mut cancelled) = watch::channel(false);
    probe(&executable, directory.path(), &mut cancelled).await
}

impl AiProvider for CodexCli {
    fn analyze<'a>(&'a self, config: &'a ProviderConfig, _: Option<String>, context: &'a str, focus: &'a [Focus], cancelled: watch::Receiver<bool>) -> ProviderFuture<'a> {
        Box::pin(request(config, context, focus, cancelled))
    }
}

async fn request(config: &ProviderConfig, context: &str, focus: &[Focus], mut cancelled: watch::Receiver<bool>) -> Result<(Analysis, Option<Usage>)> {
    crate::provider::validate_config(config)?;
    if config.kind != ProviderKind::CodexCli { return Err(cli_error("Select the Codex provider before using Codex CLI.")); }
    if context.len() > CONTEXT_LIMIT { return Err(AppError::new("limit", "The prepared context exceeds the analysis limit.")); }
    let executable = executable(&config.codex_path)?;
    let directory = tempfile::tempdir().map_err(|_| cli_error("A private Codex working folder could not be created."))?;
    let status = probe(&executable, directory.path(), &mut cancelled).await?;
    if !status.authenticated { return Err(AppError::new("codex_auth", status.message)); }
    let schema = directory.path().join("analysis.schema.json");
    tokio::fs::write(&schema, analysis::schema().to_string()).await.map_err(|_| cli_error("The Codex response schema could not be prepared."))?;
    let instructions = directory.path().join("instructions.md");
    tokio::fs::write(&instructions, analysis::SYSTEM_PROMPT).await.map_err(|_| cli_error("Codex instructions could not be prepared."))?;
    let mut cmd = command(&executable, directory.path());
    cmd.args(["exec", "--ignore-user-config", "--ignore-rules", "--strict-config", "--ephemeral", "--skip-git-repo-check", "--sandbox", "read-only", "--json", "--color", "never", "--output-schema"]).arg(&schema);
    for feature in DISABLED_FEATURES { cmd.args(["--disable", feature]); }
    for setting in [
        "approval_policy=\"never\"", "forced_login_method=\"chatgpt\"", "model_provider=\"openai\"",
        "cli_auth_credentials_store=\"auto\"",
        "mcp_servers={}",
        "web_search=\"disabled\"", "project_doc_max_bytes=0", "skills.include_instructions=false", "skills.bundled.enabled=false",
        "tools.update_plan.enabled=false", "tools.experimental_request_user_input.enabled=false",
        "history.persistence=\"none\"", "analytics.enabled=false", "otel.exporter=\"none\"", "otel.trace_exporter=\"none\"", "otel.metrics_exporter=\"none\"", "otel.log_user_prompt=false",
    ] { cmd.args(["--config", setting]); }
    cmd.arg("--config").arg(format!("model_instructions_file={}", serde_json::to_string(&instructions.to_string_lossy()).map_err(|_| cli_error("Codex instructions could not be configured."))?));
    for (key, path) in [("sqlite_home", directory.path().join("state")), ("log_dir", directory.path().join("logs"))] {
        cmd.arg("--config").arg(format!("{key}={}", serde_json::to_string(&path.to_string_lossy()).map_err(|_| cli_error("Codex private storage could not be configured."))?));
    }
    if !config.codex_model.trim().is_empty() { cmd.arg(format!("--model={}", config.codex_model)); }
    cmd.arg("-");
    let output = run(cmd, context.as_bytes(), &mut cancelled, DEADLINE).await?;
    if !output.status.success() {
        // CLI diagnostics may contain prompts or credentials. Never expose them.
        return Err(cli_error("Codex could not complete the analysis. Check ChatGPT sign-in, plan limits, CLI compatibility, and organization policy. No API fallback was attempted."));
    }
    parse_events(&output.stdout, focus)
}

fn parse_events(bytes: &[u8], focus: &[Focus]) -> Result<(Analysis, Option<Usage>)> {
    let bad = || AppError::new("invalid_response", "Codex returned an unusable analysis. Nothing was saved.");
    let text = std::str::from_utf8(bytes).map_err(|_| bad())?;
    let mut final_text = None;
    let mut usage = None;
    let mut completed = false;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let event: Value = serde_json::from_str(line).map_err(|_| bad())?;
        match event.get("type").and_then(Value::as_str) {
            Some("item.completed") => match event.pointer("/item/type").and_then(Value::as_str) {
                Some("agent_message") => { final_text = event.pointer("/item/text").and_then(Value::as_str).map(str::to_owned); }
                // Codex also uses error items for non-fatal configuration
                // warnings, deprecations and model-routing notices. A completed
                // turn with a valid final response is still a successful result.
                Some("reasoning" | "error" | "todo_list") => {},
                Some("command_execution" | "file_change" | "mcp_tool_call" | "collab_tool_call" | "web_search") => return Err(cli_error("Codex reported tool activity instead of a data-only analysis. The result was discarded.")),
                _ => return Err(bad()),
            },
            Some("item.started" | "item.updated") => {
                match event.pointer("/item/type").and_then(Value::as_str) {
                    Some("reasoning" | "agent_message" | "error" | "todo_list") => {},
                    Some("command_execution" | "file_change" | "mcp_tool_call" | "collab_tool_call" | "web_search") => return Err(cli_error("Codex reported tool activity instead of a data-only analysis. The result was discarded.")),
                    _ => return Err(bad()),
                }
            }
            Some("turn.completed") => {
                completed = true;
                usage = event.get("usage").and_then(|u| Some(Usage { input_tokens: u.get("input_tokens")?.as_u64()?, output_tokens: u.get("output_tokens")?.as_u64()? }));
            }
            Some("thread.started" | "turn.started") => {},
            _ => return Err(bad()),
        }
    }
    let final_text = final_text.filter(|text| text.len() <= 128_000).ok_or_else(bad)?;
    if !completed { return Err(bad()); }
    let analysis: Analysis = serde_json::from_str(&final_text).map_err(|_| bad())?;
    analysis::validate_response(&analysis, focus)?;
    Ok((analysis, usage))
}
