//! Offline native subprocess fixture. Never authenticates or connects to a service.
use std::{env, fs, io::{self, Read}, process, thread, time::Duration};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let executable = env::current_exe().unwrap();
    let name = executable.file_stem().unwrap().to_string_lossy();
    let folder = executable.parent().unwrap();
    assert!(env::var_os("OPENAI_API_KEY").is_none());
    assert!(env::var_os("CODEX_API_KEY").is_none());
    assert!(env::var_os("CODEX_ACCESS_TOKEN").is_none());
    assert!(env::var_os("CODEX_THREAD_ID").is_none());
    if args.iter().any(|arg| arg == "--version") { println!("codex-cli 0.147.0-mock"); return; }
    if args.iter().any(|arg| arg == "--help") {
        println!("--ignore-user-config --ignore-rules --ephemeral --output-schema --json --strict-config"); return;
    }
    if args.iter().any(|arg| arg == "login") {
        if name.contains("api-auth") { eprintln!("Logged in using an API key - fake-private-key"); }
        else if name.contains("signed-out") { eprintln!("Not logged in"); process::exit(1); }
        else { eprintln!("Logged in using ChatGPT"); }
        return;
    }
    assert_eq!(args[0], "exec");
    for required in ["--ignore-user-config", "--ignore-rules", "--ephemeral", "--strict-config", "--json", "--output-schema", "read-only", "forced_login_method=\"chatgpt\"", "history.persistence=\"none\"", "mcp_servers={}", "shell_tool", "unified_exec", "plugins", "apps", "hooks", "browser_use", "multi_agent"] {
        assert!(args.iter().any(|arg| arg == required), "Missing safety setting: {}", required);
    }
    assert!(!args.iter().any(|arg| arg.contains("untrustedRepositoryDiff") || arg.contains("fixture-sensitive-value")));
    assert!(!env::current_dir().unwrap().join(".git").exists());
    let schema_index = args.iter().position(|arg| arg == "--output-schema").unwrap() + 1;
    assert!(fs::read_to_string(&args[schema_index]).unwrap().contains("attentionPercent"));
    let mut input = String::new(); io::stdin().read_to_string(&mut input).unwrap();
    assert!(input.contains("untrustedRepositoryDiff"));
    assert!(!input.contains("fixture-sensitive-value"));
    if name.contains("custom") {
        assert_eq!(fs::read_to_string(&args[schema_index]).unwrap(), fs::read_to_string(folder.join("expected-schema.txt")).unwrap());
        assert_eq!(input, fs::read_to_string(folder.join("expected-context.txt")).unwrap());
        assert!(input.contains("customInstructions") && input.contains("GLOBAL_GUIDELINE_MARKER") && input.contains("PROJECT_CONTEXT_MARKER"));
        let setting = args.iter().find_map(|arg| arg.strip_prefix("model_instructions_file=")).unwrap();
        let path = setting.trim_matches('"').replace("\\\\", "\\");
        assert_eq!(fs::read_to_string(path).unwrap(), fs::read_to_string(folder.join("expected-instructions.txt")).unwrap());
    }
    if name.contains("failure") { eprintln!("fake-private-key and raw context must never reach the UI"); process::exit(7); }
    if name.contains("oversized") { print!("{}", "x".repeat(1_000_001)); return; }
    if name.contains("delayed") {
        fs::write(folder.join("started"), b"ready").unwrap();
        thread::sleep(Duration::from_millis(700));
        fs::write(folder.join("finished"), b"orphan process").unwrap();
    }
    print!("{}", fs::read_to_string(folder.join("response.jsonl")).unwrap());
}
