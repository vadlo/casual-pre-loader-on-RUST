//! `core.util.text`

pub const DEFAULT_LIST_LIMIT: usize = 10;
pub const DEFAULT_INLINE_LIMIT: usize = 5;

fn more(remaining: usize, noun: &str) -> String {
    let noun = if remaining == 1 { noun.strip_suffix('s').unwrap_or(noun) } else { noun };
    if noun.is_empty() {
        format!("{remaining} more")
    } else {
        format!("{remaining} more {noun}")
    }
}

pub fn bullet_list(items: &[String], limit: usize, noun: &str, bullet: &str) -> String {
    let mut lines: Vec<String> = items.iter().take(limit).map(|i| format!("{bullet}{i}")).collect();
    if items.len() > limit {
        lines.push(format!("{bullet}... and {}", more(items.len() - limit, noun)));
    }
    lines.join("\n")
}

pub fn inline_list(items: &[String], limit: usize, noun: &str, empty: &str) -> String {
    let shown: Vec<String> = items.iter().take(limit).cloned().collect();
    if shown.is_empty() {
        return empty.to_string();
    }
    let mut text = shown.join(", ");
    if items.len() > limit {
        text += &format!(", and {}", more(items.len() - limit, noun));
    }
    text
}
