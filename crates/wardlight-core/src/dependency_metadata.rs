use git2::{Oid, Repository};
use serde_json::Value;
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

pub(crate) fn supported(path: &Path) -> bool {
    matches!(path.file_name().and_then(|s| s.to_str()), Some("package-lock.json" | "Package.resolved"))
}

fn safe(value: &str) -> bool {
    !value.is_empty() && value.len() <= 120 && !value.chars().any(char::is_control)
        && !value.contains("://") && !crate::repository::likely_sensitive(value)
}

fn entries(repo: &Repository, oid: Oid, path: &Path) -> Option<BTreeMap<String, String>> {
    if oid.is_zero() { return Some(BTreeMap::new()); }
    let blob = repo.find_blob(oid).ok()?;
    let value: Value = serde_json::from_slice(blob.content()).ok()?;
    let mut result = BTreeMap::new();
    if path.file_name()?.to_str()? == "package-lock.json" {
        if !matches!(value.get("lockfileVersion")?.as_u64()?, 2 | 3) { return None; }
        let packages = value.get("packages")?.as_object()?;
        let root = packages.get("")?.as_object()?;
        for (section, label) in [("dependencies", "dependency"), ("optionalDependencies", "optional dependency"), ("peerDependencies", "peer dependency"), ("devDependencies", "development dependency")] {
            if let Some(dependencies) = root.get(section).and_then(Value::as_object) {
                for name in dependencies.keys() {
                    let version = packages.get(&format!("node_modules/{name}")).and_then(|package| package.get("version")).and_then(Value::as_str);
                    if let Some(version) = version.filter(|v| safe(name) && safe(v)) { result.insert(format!("{label} {name}"), version.into()); }
                }
            }
        }
    } else {
        let version = value.get("version")?.as_u64()?;
        let pins = match version {
            1 => value.get("object")?.get("pins")?.as_array()?,
            2 | 3 => value.get("pins")?.as_array()?,
            _ => return None,
        };
        for pin in pins {
            let name = pin.get(if version == 1 { "package" } else { "identity" })?.as_str()?;
            let state = pin.get("state")?;
            let version = state.get("version").and_then(Value::as_str).or_else(|| state.get("revision").and_then(Value::as_str))?;
            if safe(name) && safe(version) { result.insert(format!("resolved dependency {name}"), version.into()); }
        }
    }
    Some(result)
}

pub(crate) fn patch(repo: &Repository, old: Oid, new: Oid, path: &Path) -> Option<String> {
    let before = entries(repo, old, path)?;
    let after = entries(repo, new, path)?;
    let names: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    let mut body = String::new();
    for name in names {
        // The caller's per-file 10 KB limit will explicitly mark this as partial.
        if body.len() > 20_000 { break; }
        if before.get(name) == after.get(name) { continue; }
        if let Some(version) = before.get(name) { body.push_str(&format!("-{}: {}\n", serde_json::to_string(name).ok()?, serde_json::to_string(version).ok()?)); }
        if let Some(version) = after.get(name) { body.push_str(&format!("+{}: {}\n", serde_json::to_string(name).ok()?, serde_json::to_string(version).ok()?)); }
    }
    if body.is_empty() { return Some(body); }
    // Do not transmit repository URLs, integrity hashes, script metadata, or a
    // complete transitive npm tree. Every emitted value comes from committed JSON.
    let name = path.to_string_lossy();
    Some(format!("diff --git a/{name} b/{name}\n--- a/{name}\n+++ b/{name}\n@@ dependency name/version projection @@\n{body}"))
}
