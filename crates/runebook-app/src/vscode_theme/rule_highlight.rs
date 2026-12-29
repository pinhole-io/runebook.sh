use super::color::{PROBES, TokenRule};
use super::*;

pub(super) fn token_rules(value: Option<&Value>) -> Vec<TokenRule> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    items.iter().filter_map(token_rule).collect()
}

pub(super) fn token_rule(value: &Value) -> Option<TokenRule> {
    let settings = value.get("settings")?;
    let foreground = settings
        .get("foreground")
        .and_then(Value::as_str)
        .map(str::to_string);
    let font_style = settings
        .get("fontStyle")
        .and_then(Value::as_str)
        .map(str::to_string);
    if foreground.is_none() && font_style.is_none() {
        return None;
    }
    let scopes = match value.get("scope")? {
        Value::String(text) => split_scopes(text),
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .flat_map(split_scopes)
            .collect(),
        _ => return None,
    };
    if scopes.is_empty() {
        return None;
    }
    Some(TokenRule {
        scopes,
        foreground,
        font_style,
    })
}

pub(super) fn split_scopes(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(str::to_string)
        .collect()
}

/// Longest matching scope wins. A later rule wins a tie.
pub(super) fn best_rule<'a>(rules: &'a [TokenRule], probe: &str) -> Option<&'a TokenRule> {
    let mut best: Option<(usize, usize, &TokenRule)> = None;
    for (index, rule) in rules.iter().enumerate() {
        for scope in &rule.scopes {
            let Some(score) = scope_score(scope, probe) else {
                continue;
            };
            let replace = match best {
                None => true,
                Some((best_score, best_index, _)) => {
                    score > best_score || (score == best_score && index >= best_index)
                }
            };
            if replace {
                best = Some((score, index, rule));
            }
        }
    }
    best.map(|(_, _, rule)| rule)
}

pub(super) fn scope_score(selector: &str, probe: &str) -> Option<usize> {
    let scope = selector.split_whitespace().next_back()?.trim();
    if scope.is_empty() {
        return None;
    }
    let matches = probe == scope
        || probe
            .strip_prefix(scope)
            .is_some_and(|rest| rest.starts_with('.'));
    if !matches {
        return None;
    }
    Some(scope.split('.').filter(|part| !part.is_empty()).count())
}

pub(super) fn highlight_style(
    colors: &Map<String, Value>,
    rules: &[TokenRule],
) -> HighlightThemeStyle {
    let mut obj = Map::new();
    set_highlight(&mut obj, colors, "editor.background", "editor.background");
    set_highlight(&mut obj, colors, "editor.foreground", "editor.foreground");
    set_highlight(
        &mut obj,
        colors,
        "editor.active_line.background",
        "editor.lineHighlightBackground",
    );
    set_highlight(
        &mut obj,
        colors,
        "editor.line_number",
        "editorLineNumber.foreground",
    );
    set_highlight(
        &mut obj,
        colors,
        "editor.active_line_number",
        "editorLineNumber.activeForeground",
    );
    set_highlight(
        &mut obj,
        colors,
        "editor.invisible",
        "editorWhitespace.foreground",
    );
    set_highlight(
        &mut obj,
        colors,
        "editor.gutter.background",
        "editorGutter.background",
    );
    set_highlight(&mut obj, colors, "error", "editorError.foreground");
    set_highlight(&mut obj, colors, "warning", "editorWarning.foreground");
    set_highlight(&mut obj, colors, "info", "editorInfo.foreground");
    set_highlight(&mut obj, colors, "hint", "editorHint.foreground");

    let mut syntax = Map::new();
    for (probe, slots) in PROBES {
        let Some(rule) = best_rule(rules, probe) else {
            continue;
        };
        let Some(style) = style_json(rule) else {
            continue;
        };
        for slot in *slots {
            syntax.insert((*slot).to_string(), style.clone());
        }
    }
    if !syntax.is_empty() {
        obj.insert("syntax".to_string(), Value::Object(syntax));
    }
    serde_json::from_value(Value::Object(obj)).unwrap_or_default()
}

pub(super) fn set_highlight(
    obj: &mut Map<String, Value>,
    colors: &Map<String, Value>,
    kit: &str,
    vscode: &str,
) {
    let Some(raw) = colors.get(vscode).and_then(Value::as_str) else {
        return;
    };
    let Some(hex) = highlight_hex(raw) else {
        return;
    };
    obj.insert(kit.to_string(), Value::String(hex));
}

pub(super) fn style_json(rule: &TokenRule) -> Option<Value> {
    let mut style = Map::new();
    if let Some(raw) = rule.foreground.as_deref()
        && let Some(hex) = highlight_hex(raw)
    {
        style.insert("color".to_string(), Value::String(hex));
    }
    if let Some(font_style) = rule.font_style.as_deref() {
        let words: Vec<&str> = font_style.split_whitespace().collect();
        if words.iter().any(|word| word.eq_ignore_ascii_case("italic")) {
            style.insert(
                "font_style".to_string(),
                Value::String("italic".to_string()),
            );
        }
        if words.iter().any(|word| word.eq_ignore_ascii_case("bold")) {
            style.insert("font_weight".to_string(), serde_json::json!(700));
        }
    }
    if style.is_empty() {
        None
    } else {
        Some(Value::Object(style))
    }
}

pub(super) fn highlight_hex(raw: &str) -> Option<String> {
    let parsed = try_parse_color(raw).ok()?;
    if raw.starts_with('#') {
        Some(raw.to_string())
    } else {
        Some(parsed.to_hex())
    }
}
