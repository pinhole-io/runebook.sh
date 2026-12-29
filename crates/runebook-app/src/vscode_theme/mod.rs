//! A VS Code color theme, mapped onto a GPUI Kit theme.
//!
//! The file uses `name`, `type`, `colors`, and `tokenColors`.
//! One `include` may name a `.json` file in the same folder.
//! `semanticTokenColors` is ignored.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use gpui_kit::SharedString;
use gpui_kit::component::highlighter::HighlightThemeStyle;
use gpui_kit::component::{Colorize, ThemeConfig, ThemeMode, try_parse_color};
use serde_json::{Map, Value};

mod color;
mod rule_highlight;

use color::{apply_colors, spacing_number};
#[cfg(test)]
use rule_highlight::scope_score;
use rule_highlight::{highlight_style, token_rules};

/// Largest theme file the app will read.
pub(crate) const MAX_THEME_BYTES: u64 = 1024 * 1024;

/// Heading scale used when a theme omits `runebook.spacing`.
pub(crate) const DEFAULT_SPACING: NoteSpacing = NoteSpacing {
    paragraph_gap: 1.0,
    heading_before: 1.0,
    heading_1: 1.4,
    heading_2: 1.2,
};

const DEFAULT_FONT: &str = "Noto Sans";
const DEFAULT_MONO: &str = "Noto Sans Mono";
const DEFAULT_FONT_SIZE: f32 = 14.;
const DEFAULT_MONO_SIZE: f32 = 13.;
const DEFAULT_RADIUS: usize = 6;
const DEFAULT_RADIUS_LG: usize = 8;

/// Heading scale and paragraph gap from a theme file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NoteSpacing {
    pub paragraph_gap: f32,
    /// Extra space before a heading that follows text, a table, or another block.
    pub heading_before: f32,
    pub heading_1: f32,
    pub heading_2: f32,
}

/// One theme the window can apply.
#[derive(Clone, Debug)]
pub(crate) struct LoadedTheme {
    pub(crate) name: String,
    pub(crate) config: ThemeConfig,
    pub(crate) spacing: NoteSpacing,
}

/// Why a theme file was not used.
///
/// The text is the file name and a short reason. It does not include the file body.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ThemeError {
    file: String,
    reason: &'static str,
}

impl std::fmt::Display for ThemeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file, self.reason)
    }
}

impl ThemeError {
    fn new(file: &str, reason: &'static str) -> Self {
        Self {
            file: file.to_string(),
            reason,
        }
    }
}

/// Read one theme file. `include` is resolved in the parent folder.
pub(crate) fn read_theme_path(path: &Path) -> Result<LoadedTheme, ThemeError> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("theme");
    let text = read_regular(path, file_name, "not a theme")?;
    parse_named(file_name, &text, path.parent())
}

/// Read every regular `.json` file in `dir`. A bad file is skipped.
///
/// A symlink is skipped. Two files with one name keep the later file name.
pub(crate) fn load_dir(dir: &Path) -> Vec<LoadedTheme> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        paths.push(path);
    }
    paths.sort();
    let mut themes: Vec<LoadedTheme> = Vec::new();
    for path in paths {
        match read_theme_path(&path) {
            Ok(theme) => {
                if let Some(slot) = themes.iter_mut().find(|item| item.name == theme.name) {
                    *slot = theme;
                } else {
                    themes.push(theme);
                }
            }
            Err(err) => eprintln!("runebook: skipped theme {err}"),
        }
    }
    themes
}

/// Parse theme JSON. `dir` is the folder used for `include`.
pub(crate) fn parse_named(
    file_name: &str,
    text: &str,
    dir: Option<&Path>,
) -> Result<LoadedTheme, ThemeError> {
    let value: Value =
        serde_json::from_str(text).map_err(|_| ThemeError::new(file_name, "not a color theme"))?;
    let value = resolve_include(file_name, value, dir)?;
    map_theme(file_name, &value)
}

fn resolve_include(file_name: &str, value: Value, dir: Option<&Path>) -> Result<Value, ThemeError> {
    let Some(include) = value.get("include") else {
        return Ok(value);
    };
    let Some(include) = include.as_str() else {
        return Err(ThemeError::new(file_name, "bad include"));
    };
    let Some(dir) = dir else {
        return Err(ThemeError::new(file_name, "bad include"));
    };
    let base = read_include(dir, include, file_name)?;
    Ok(merge_theme(base, value))
}

fn read_include(dir: &Path, include: &str, theme_file: &str) -> Result<Value, ThemeError> {
    let Some(name) = include_file_name(include) else {
        return Err(ThemeError::new(theme_file, "bad include"));
    };
    if name == theme_file {
        return Err(ThemeError::new(theme_file, "bad include"));
    }
    let path = dir.join(name);
    if path.parent() != Some(dir) {
        return Err(ThemeError::new(theme_file, "bad include"));
    }
    let text = read_regular(&path, theme_file, "bad include")?;
    serde_json::from_str(&text).map_err(|_| ThemeError::new(theme_file, "bad include"))
}

/// A single `.json` file name. No slash, no `..`, and no second path segment.
fn include_file_name(value: &str) -> Option<&str> {
    if value.is_empty()
        || value.contains('/')
        || value.contains('\\')
        || value.contains("..")
        || !value.ends_with(".json")
    {
        return None;
    }
    if Path::new(value).components().count() != 1 {
        return None;
    }
    Some(value)
}

fn read_regular(path: &Path, file_name: &str, reason: &'static str) -> Result<String, ThemeError> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| ThemeError::new(file_name, reason))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(ThemeError::new(file_name, reason));
    }
    if meta.len() > MAX_THEME_BYTES {
        return Err(ThemeError::new(file_name, "too large"));
    }
    let mut file = File::open(path).map_err(|_| ThemeError::new(file_name, reason))?;
    let mut buf = Vec::new();
    file.by_ref()
        .take(MAX_THEME_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|_| ThemeError::new(file_name, reason))?;
    if buf.len() as u64 > MAX_THEME_BYTES {
        return Err(ThemeError::new(file_name, "too large"));
    }
    String::from_utf8(buf).map_err(|_| ThemeError::new(file_name, "not a color theme"))
}

fn merge_theme(mut base: Value, outer: Value) -> Value {
    let Some(outer_obj) = outer.as_object().cloned() else {
        return base;
    };
    if !base.is_object() {
        base = Value::Object(Map::new());
    }
    let Some(base_obj) = base.as_object_mut() else {
        return Value::Object(outer_obj);
    };
    merge_object(base_obj, &outer_obj, "colors");
    merge_object(base_obj, &outer_obj, "runebook");
    let mut tokens = Vec::new();
    if let Some(Value::Array(items)) = base_obj.get("tokenColors") {
        tokens.extend(items.clone());
    }
    if let Some(Value::Array(items)) = outer_obj.get("tokenColors") {
        tokens.extend(items.clone());
    }
    if !tokens.is_empty() {
        base_obj.insert("tokenColors".to_string(), Value::Array(tokens));
    }
    for key in ["name", "type"] {
        if let Some(value) = outer_obj.get(key) {
            base_obj.insert(key.to_string(), value.clone());
        }
    }
    base_obj.remove("include");
    base
}

fn merge_object(base: &mut Map<String, Value>, outer: &Map<String, Value>, key: &str) {
    let Some(outer_value) = outer.get(key) else {
        return;
    };
    let Some(outer_map) = outer_value.as_object() else {
        base.insert(key.to_string(), outer_value.clone());
        return;
    };
    match base.get_mut(key) {
        Some(Value::Object(base_map)) => {
            for (name, value) in outer_map {
                base_map.insert(name.clone(), value.clone());
            }
        }
        _ => {
            base.insert(key.to_string(), outer_value.clone());
        }
    }
}

fn map_theme(file_name: &str, value: &Value) -> Result<LoadedTheme, ThemeError> {
    let Some(root) = value.as_object() else {
        return Err(ThemeError::new(file_name, "not a color theme"));
    };
    let name = root
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| ThemeError::new(file_name, "not a color theme"))?;
    let mode = match root.get("type").and_then(Value::as_str) {
        Some("dark") => ThemeMode::Dark,
        Some("light") => ThemeMode::Light,
        _ => return Err(ThemeError::new(file_name, "not a color theme")),
    };
    let colors = root.get("colors").and_then(Value::as_object);
    let empty = Map::new();
    let colors = colors.unwrap_or(&empty);
    let rules = token_rules(root.get("tokenColors"));
    let (font, spacing) = runebook_extras(root.get("runebook"));

    let mut config = ThemeConfig {
        name: SharedString::from(name.to_string()),
        mode,
        font_family: Some(SharedString::from(font.family)),
        font_size: Some(font.size),
        mono_font_family: Some(SharedString::from(font.mono)),
        mono_font_size: Some(font.mono_size),
        radius: Some(font.radius),
        radius_lg: Some(font.radius_lg),
        highlight: Some(highlight_style(colors, &rules)),
        ..ThemeConfig::default()
    };
    apply_colors(&mut config, colors);
    Ok(LoadedTheme {
        name: name.to_string(),
        config,
        spacing,
    })
}

struct FontExtras {
    family: String,
    size: f32,
    mono: String,
    mono_size: f32,
    radius: usize,
    radius_lg: usize,
}

fn runebook_extras(value: Option<&Value>) -> (FontExtras, NoteSpacing) {
    let obj = value.and_then(Value::as_object);
    let font = FontExtras {
        family: obj
            .and_then(|item| item.get("font.family"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| DEFAULT_FONT.to_string()),
        size: obj
            .and_then(|item| item.get("font.size"))
            .and_then(Value::as_f64)
            .map(|size| size as f32)
            .unwrap_or(DEFAULT_FONT_SIZE),
        mono: obj
            .and_then(|item| item.get("mono_font.family"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| DEFAULT_MONO.to_string()),
        mono_size: obj
            .and_then(|item| item.get("mono_font.size"))
            .and_then(Value::as_f64)
            .map(|size| size as f32)
            .unwrap_or(DEFAULT_MONO_SIZE),
        radius: obj
            .and_then(|item| item.get("radius"))
            .and_then(Value::as_u64)
            .and_then(|size| usize::try_from(size).ok())
            .unwrap_or(DEFAULT_RADIUS),
        radius_lg: obj
            .and_then(|item| item.get("radius.lg"))
            .and_then(Value::as_u64)
            .and_then(|size| usize::try_from(size).ok())
            .unwrap_or(DEFAULT_RADIUS_LG),
    };
    let spacing_value = obj.and_then(|item| item.get("spacing"));
    let spacing = NoteSpacing {
        paragraph_gap: spacing_number(
            spacing_value,
            "paragraph_gap",
            DEFAULT_SPACING.paragraph_gap,
        ),
        heading_before: spacing_number(
            spacing_value,
            "heading_before",
            DEFAULT_SPACING.heading_before,
        ),
        heading_1: spacing_number(spacing_value, "heading.1", DEFAULT_SPACING.heading_1),
        heading_2: spacing_number(spacing_value, "heading.2", DEFAULT_SPACING.heading_2),
    };
    (font, spacing)
}

#[cfg(test)]
mod tests;
