use crate::{analysis::{invalid, text}, model::*};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind { Metadata, Context, Removed, Added }

#[derive(Clone)]
struct EvidenceLine { text: String, kind: LineKind, file: String, commit: u16, hunk: usize }

#[derive(Clone)]
pub(crate) struct Evidence { lines: Vec<EvidenceLine> }

impl Evidence {
    // Only actual changed source/declaration lines can support attribution.
    pub(crate) fn changed_line(&self, index: u32) -> Option<(u16, &str, &str, bool)> {
        let line = self.lines.get(index.checked_sub(1)? as usize)?;
        if line.file.is_empty() || line.text.trim().is_empty() || !matches!(line.kind, LineKind::Added | LineKind::Removed) { return None; }
        Some((line.commit, &line.file, &line.text, line.kind == LineKind::Added))
    }

    pub(crate) fn deletion_only_hunk(&self, index: u32) -> bool {
        let Some(line) = index.checked_sub(1).and_then(|index| self.lines.get(index as usize)) else { return false; };
        line.kind == LineKind::Removed && !self.lines.iter().any(|other| other.hunk == line.hunk && other.kind == LineKind::Added)
    }

    // Repeated text cannot establish which occurrence survives. Ignore inherited
    // merge copies only when validating an original (non-merge) contribution.
    pub(crate) fn unique_change(&self, index: u32, merge_indexes: &HashSet<u16>) -> bool {
        let Some(line) = index.checked_sub(1).and_then(|index| self.lines.get(index as usize)) else { return false; };
        self.lines.iter().filter(|other| other.file == line.file && other.text == line.text && other.kind == line.kind
            && (other.commit == line.commit || !merge_indexes.contains(&other.commit))).count() == 1
    }
}

pub(crate) fn annotate(diff: &str) -> (String, Evidence) {
    let mut result = String::new(); let mut lines = Vec::new();
    let mut file = String::new(); let mut commit = 0; let mut hunk = false; let mut hunk_id = 0;
    for (index, line) in diff.lines().enumerate() {
        if let Some(rest) = line.strip_prefix("Commit ") {
            commit = rest.split(':').next().and_then(|n| n.parse().ok()).unwrap_or(0);
            hunk = false; file.clear();
        }
        if line.starts_with("diff --git ") { file = line.into(); hunk = false; }
        let (kind, value) = if line.starts_with("@@") { hunk = true; hunk_id = index + 1; (LineKind::Metadata, line) }
            else if hunk { match line.as_bytes().first().copied() {
                Some(b'-') => (LineKind::Removed, &line[1..]), Some(b'+') => (LineKind::Added, &line[1..]),
                Some(b' ') => (LineKind::Context, &line[1..]), _ => (LineKind::Metadata, line),
            }} else { (LineKind::Metadata, line) };
        result.push_str(&format!("[{}] {line}\n", index + 1));
        lines.push(EvidenceLine { text: value.into(), kind, file: file.clone(), commit, hunk: hunk_id });
    }
    (result, Evidence { lines })
}

fn valid_name(value: &str) -> bool {
    !value.is_empty() && value == value.trim() && value.len() <= 120 && !value.starts_with('/') && !value.contains("..") && !value.contains("://")
        && value.chars().all(|c| c.is_alphanumeric() || " @/._:+-".contains(c))
        && !crate::repository::likely_sensitive(value)
}

pub(crate) fn validate(analysis: &Analysis) -> Result<()> {
    if analysis.environment_changes.len() > 3 { return Err(invalid()); }
    let mut names = HashSet::new();
    for notice in &analysis.environment_changes {
        if !valid_name(&notice.name) || !names.insert((notice.kind as u8, notice.name.to_lowercase()))
            || (notice.kind == EnvironmentKind::Dependency && notice.name.chars().any(char::is_whitespace))
            || notice.previous == notice.current || !text(&notice.summary, 320, false) || !text(&notice.role, 200, true)
            || notice.summary.contains("://") || notice.role.contains("://")
            || [&notice.previous, &notice.current].iter().any(|v| v.as_ref().is_some_and(|s| !text(s, 80, false) || s.contains("://")))
            || notice.hint_ids.len() > 2 || notice.commit_indexes.len() > 100 || notice.evidence.role_lines.len() > 3
            || notice.evidence.name_line == 0 || notice.previous.is_some() != notice.evidence.before_line.is_some()
            || notice.current.is_some() != notice.evidence.after_line.is_some()
            || (notice.role.trim().is_empty() && (!notice.hint_ids.is_empty() || !notice.evidence.role_lines.is_empty()))
            || (!notice.role.is_empty() && notice.role.trim().is_empty())
            || (!notice.role.trim().is_empty() && notice.evidence.role_lines.is_empty())
            || std::iter::once(notice.evidence.name_line).chain(notice.evidence.before_line).chain(notice.evidence.after_line)
                .chain(notice.evidence.role_lines.iter().copied()).any(|n| !(1..=10000).contains(&n)) { return Err(invalid()); }
        let mut hints = HashSet::new();
        for id in &notice.hint_ids {
            if !hints.insert(id) || !analysis.hints.iter().any(|hint| hint.id == *id && !hint.why.trim().is_empty()) { return Err(invalid()); }
        }
        let mut indexes = HashSet::new();
        if notice.commit_indexes.iter().any(|i| !(1..=100).contains(i) || !indexes.insert(*i)) { return Err(invalid()); }
        if analysis.map.features.iter().any(|f| f.label.eq_ignore_ascii_case(&notice.name)) { return Err(invalid()); }
    }
    Ok(())
}

fn token(text: &str, value: &str, name: bool) -> bool {
    text.match_indices(value).any(|(start, _)| {
        let before = text[..start].chars().next_back(); let after = text[start + value.len()..].chars().next();
        let part = |c: char| c.is_alphanumeric() || "._+-".contains(c) || (name && "/@:".contains(c));
        before.is_none_or(|c| !part(c)) && after.is_none_or(|c| !part(c) || (name && c == ':'))
    })
}

fn json_line(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str(text).ok().or_else(|| serde_json::from_str(&format!("{{{}}}", text.trim().trim_end_matches(','))).ok())
}

fn dependency_in_json(value: &serde_json::Value, name: &str, version: &str) -> bool {
    match value {
        serde_json::Value::Object(fields) => fields.iter().any(|(key, value)| {
            let named = key == name || ["dependency ", "optional dependency ", "peer dependency ", "development dependency ", "resolved dependency "]
                .iter().any(|prefix| key.strip_prefix(prefix) == Some(name));
            (named && (value.as_str() == Some(version) || value.get("version").and_then(|v| v.as_str()) == Some(version)))
                || dependency_in_json(value, name, version)
        }),
        serde_json::Value::Array(items) => items.iter().any(|value| dependency_in_json(value, name, version)),
        _ => false,
    }
}

fn dependency_value(rest: &str, version: &str) -> bool {
    let rest = rest.trim();
    // Common Cargo inline tables put the literal version first.
    let rest = if let Some(table) = rest.strip_prefix('{') {
        let Some(value) = table.trim_start().strip_prefix("version").and_then(|s| s.trim_start().strip_prefix('=')) else { return false; };
        value.trim_start()
    } else { rest };
    for quote in ['"', '\''] {
        if let Some(tail) = rest.strip_prefix(&format!("{quote}{version}{quote}")) {
            let tail = tail.trim_start();
            return tail.is_empty() || tail.starts_with([',', '}', '#', ';']);
        }
    }
    rest.split('#').next().unwrap_or("").trim().trim_end_matches(',').trim() == version
}

fn inline_dependency(text: &str, name: &str, version: &str) -> bool {
    if let Some(value) = json_line(text) { return dependency_in_json(&value, name, version); }
    // Recognize literal declarations, not arbitrary co-occurrence on a line.
    // JSON (including minified manifests) is parsed above to keep keys and values paired.
    for quote in ['"', '\''] {
        if text.contains(&format!("{quote}{name}:{version}{quote}")) { return true; } // Gradle coordinates
        let key = format!("{quote}{name}{quote}");
        if let Some((_, rest)) = text.split_once(&key) {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=').or_else(|| rest.strip_prefix(':')).or_else(|| rest.strip_prefix(',')) {
                if dependency_value(rest, version) { return true; }
            }
        }
    }
    // Unquoted TOML/YAML scalar declarations.
    if let Some(rest) = text.trim().strip_prefix(name) {
        if let Some(rest) = rest.trim_start().strip_prefix('=').or_else(|| rest.trim_start().strip_prefix(':')) {
            if dependency_value(rest, version) { return true; }
        }
    }
    // A .NET package and its version must be attributes of the same element.
    text.split('<').any(|element| {
        let element = element.split('>').next().unwrap_or("");
        let compact: String = element.chars().filter(|c| !c.is_whitespace()).collect();
        ['"', '\''].iter().any(|q| {
            ["Include", "Update"].iter().any(|key| compact.contains(&format!("{key}={q}{name}{q}")))
                && compact.contains(&format!("Version={q}{version}{q}"))
        })
    })
}

fn dependency_declaration(evidence: &Evidence, line: &EvidenceLine, name: &str, version: &str) -> bool {
    if inline_dependency(&line.text, name, version) { return true; }
    // Bounded multiline JSON dependency objects, e.g. "package": { "version": ... }.
    // Stay on one side of one hunk; never borrow a neighboring declaration's value.
    let side: Vec<_> = evidence.lines.iter().filter(|other| other.hunk == line.hunk && other.file == line.file
        && other.commit == line.commit && (other.kind == line.kind || other.kind == LineKind::Context)).collect();
    let Some(position) = side.iter().position(|other| std::ptr::eq(*other, line)) else { return false; };
    for start in position.saturating_sub(12)..=position {
        if !token(&side[start].text, name, true) { continue; }
        let mut block = String::new();
        for (end, other) in side.iter().enumerate().take((position + 13).min(side.len())).skip(start) {
            block.push_str(&other.text); block.push('\n');
            if end >= position && json_line(&block).is_some_and(|value| {
                value.as_object().is_some_and(|fields| fields.len() == 1 && fields.get(name)
                    .and_then(|v| v.get("version")).and_then(|v| v.as_str()) == Some(version))
            }) { return true; }
        }
    }
    false
}

fn requirement_keys(text: &str, version: &str) -> Vec<String> {
    fn paths(value: &serde_json::Value, version: &str, prefix: String, result: &mut Vec<String>) {
        if value.as_str() == Some(version) { result.push(prefix.clone()); }
        if let Some(fields) = value.as_object() {
            for (key, value) in fields { paths(value, version, format!("{prefix}/{key}"), result); }
        }
    }
    if text.trim() == version { return vec!["$file".into()]; } // .nvmrc and similar version-only declarations
    if let Some(value) = json_line(text) {
        let mut result = vec![]; paths(&value, version, String::new(), &mut result); return result;
    }
    let text = text.trim();
    if text.starts_with('<') {
        return text.match_indices(&format!(">{version}</")).filter_map(|(start, _)| {
            let (_, tag) = text[..start].rsplit_once('<')?;
            let tag = tag.split_whitespace().next()?;
            text[start + version.len() + 3..].starts_with(&format!("{tag}>")).then(|| tag.into())
        }).collect();
    }
    text.split(';').filter_map(|declaration| {
        let (key, value) = declaration.split_once('=').or_else(|| declaration.split_once(':'))?;
        (!key.trim().is_empty() && token(value, version, false)).then(|| key.trim().into())
    }).collect()
}

pub(crate) fn validate_evidence(analysis: &Analysis, evidence: &Evidence, final_diff: Option<&Evidence>) -> Result<()> {
    let get = |index: u32| evidence.lines.get(index.saturating_sub(1) as usize).filter(|_| index > 0).ok_or_else(invalid);
    for notice in &analysis.environment_changes {
        let name = get(notice.evidence.name_line)?;
        if name.file.is_empty() || (notice.kind == EnvironmentKind::Dependency && (name.kind == LineKind::Metadata || !token(&name.text, &notice.name, true))) { return Err(invalid()); }
        let mut commits = HashSet::new();
        let mut requirement = None::<Vec<String>>;
        for (version, index, kind) in [(&notice.previous, notice.evidence.before_line, LineKind::Removed), (&notice.current, notice.evidence.after_line, LineKind::Added)] {
            if let (Some(version), Some(index)) = (version, index) {
                let line = get(index)?;
                if line.kind != kind || line.file != name.file || !token(&line.text, version, false) { return Err(invalid()); }
                if notice.kind == EnvironmentKind::Dependency {
                    if !dependency_declaration(evidence, line, &notice.name, version) { return Err(invalid()); }
                } else {
                    let keys = requirement_keys(&line.text, version);
                    let keys: Vec<_> = keys.into_iter().filter(|key| requirement.as_ref().is_none_or(|old| old.contains(key))).collect();
                    if keys.is_empty() { return Err(invalid()); }
                    requirement = Some(keys);
                }
                if line.commit > 0 { commits.insert(line.commit); }
            }
        }
        // Each-commit evidence may describe an intermediate version. When the
        // approved request also has a complete net diff, require the same declaration
        // and endpoint values there. This is metadata validation, not impact proof.
        if let Some(final_diff) = final_diff {
            for (version, kind) in [(&notice.previous, LineKind::Removed), (&notice.current, LineKind::Added)] {
                if let Some(version) = version {
                    if !final_diff.lines.iter().any(|line| line.file == name.file && line.kind == kind && token(&line.text, version, false)
                        && if notice.kind == EnvironmentKind::Dependency { dependency_declaration(final_diff, line, &notice.name, version) }
                            else { requirement_keys(&line.text, version).iter().any(|key| requirement.as_ref().is_some_and(|keys| keys.contains(key))) }) { return Err(invalid()); }
                }
            }
        }
        if notice.commit_indexes.iter().copied().collect::<HashSet<_>>() != commits { return Err(invalid()); }
        let mut roles = HashSet::new();
        for index in &notice.evidence.role_lines {
            let line = get(*index)?;
            if !roles.insert(index) || line.kind == LineKind::Metadata || line.text.trim().is_empty() { return Err(invalid()); }
        }
    }
    Ok(())
}
