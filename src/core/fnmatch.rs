//! Python `fnmatch`-style matching (used by `fnmatch.fnmatch`, `fnmatch.fnmatchcase`, `Path.glob`).
//!
//! `*` and `?` match any character including `/` (unlike `globset`).
//! `[seq]`, `[!seq]`, `[^seq]` character classes are supported.
//! On Windows, `normcase` lowercases (and converts `\` to `/`); `fnmatchcase` does not.

pub fn normcase_win(s: &str) -> String {
    s.replace('\\', "/").to_lowercase()
}

fn match_here(name: &[char], pat: &[char]) -> bool {
    // returns true if `name` matches pattern `pat`
    if pat.is_empty() {
        return name.is_empty();
    }
    match pat[0] {
        '*' => {
            // collapse consecutive '*'
            let mut i = 0;
            while i < pat.len() && pat[i] == '*' {
                i += 1;
            }
            let rest = &pat[i..];
            if rest.is_empty() {
                return true;
            }
            for k in 0..=name.len() {
                if match_here(&name[k..], rest) {
                    return true;
                }
            }
            false
        }
        '?' => !name.is_empty() && match_here(&name[1..], &pat[1..]),
        '[' => {
            if name.is_empty() {
                return false;
            }
            match parse_class(pat) {
                Some((negated, class_chars, consumed)) => {
                    let c = name[0];
                    let in_class = class_chars.iter().any(|r| r.0 <= c && c <= r.1);
                    if in_class == negated {
                        return false;
                    }
                    match_here(&name[1..], &pat[consumed..])
                }
                None => {
                    // literal '['
                    name[0] == '[' && match_here(&name[1..], &pat[1..])
                }
            }
        }
        c => !name.is_empty() && name[0] == c && match_here(&name[1..], &pat[1..]),
    }
}

/// Parse a character class starting at `pat[0] == '['`.
/// Returns (negated, ranges, consumed_len) where consumed includes '[' and ']'.
fn parse_class(pat: &[char]) -> Option<(bool, Vec<(char, char)>, usize)> {
    let mut i = 1;
    let mut negated = false;
    if i < pat.len() && (pat[i] == '!' || pat[i] == '^') {
        negated = true;
        i += 1;
    }
    let mut ranges: Vec<(char, char)> = Vec::new();
    // a ']' as first char is literal
    let mut first = true;
    while i < pat.len() && (pat[i] != ']' || first) {
        let lo = pat[i];
        if i + 2 < pat.len() && pat[i + 1] == '-' && pat[i + 2] != ']' {
            let hi = pat[i + 2];
            ranges.push((lo, hi));
            i += 3;
        } else {
            ranges.push((lo, lo));
            i += 1;
        }
        first = false;
    }
    if i >= pat.len() {
        return None; // no closing ']'
    }
    Some((negated, ranges, i + 1))
}

pub fn fnmatchcase(name: &str, pat: &str) -> bool {
    let n: Vec<char> = name.chars().collect();
    let p: Vec<char> = pat.chars().collect();
    match_here(&n, &p)
}

/// Python `fnmatch.fnmatch` — case normalization depends on OS; we're a Windows app.
pub fn fnmatch(name: &str, pat: &str) -> bool {
    fnmatchcase(&normcase_win(name), &normcase_win(pat))
}

/// Collect files under `root`, returning paths matching `pattern`, Python `Path.glob` style.
/// Pattern may contain `**`. `root` itself is not matched.
pub fn glob(root: &std::path::Path, pattern: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let pat = pattern.replace('\\', "/");
    // patterns in this codebase are single-component or `**/...`
    if pat == "**/*" || pat == "**" {
        collect_all(root, &mut out);
        // `**/*` returns dirs and files (not root)
        out.sort();
        return out;
    }
    if let Some(rest) = pat.strip_prefix("**/") {
        // `**/x` matches x at any depth
        let mut all = Vec::new();
        collect_all(root, &mut all);
        for p in all {
            let rel = p.strip_prefix(root).unwrap_or(&p);
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            if !rel_s.split('/').next().unwrap_or("").is_empty() && fnmatch(&rel_s, rest)
                || fnmatch_anywhere(&rel_s, rest)
            {
                out.push(p.clone());
            }
        }
        out.sort();
        out.dedup();
        return out;
    }
    if pat.contains('/') {
        // match relative path
        let mut all = Vec::new();
        collect_all(root, &mut all);
        for p in all {
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            if fnmatch(&rel, &pat) {
                out.push(p.clone());
            }
        }
        out.sort();
        return out;
    }
    // single-component pattern: match immediate children
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if fnmatch(&name, &pat) {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

fn fnmatch_anywhere(rel: &str, pat: &str) -> bool {
    // `**/pat` in Python globs also match at root level
    let comps: Vec<&str> = rel.split('/').collect();
    if fnmatch(rel, pat) {
        return true;
    }
    // match pat against any suffix
    for i in 1..comps.len() {
        let tail = comps[i..].join("/");
        if fnmatch(&tail, pat) {
            return true;
        }
    }
    false
}

fn collect_all(root: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(root) {
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            out.push(p.clone());
            if p.is_dir() {
                collect_all(&p, out);
            }
        }
    }
}

pub fn rglob(root: &std::path::Path, pattern: &str) -> Vec<std::path::PathBuf> {
    // `Path.rglob(pat)` == `glob("**/" + pat)`
    let pat = format!("**/{pattern}");
    glob(root, &pat)
}
