use super::*;

pub(super) fn spacing_number(spacing: Option<&Value>, key: &str, fallback: f32) -> f32 {
    spacing
        .and_then(|item| item.get(key))
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .unwrap_or(fallback)
}

pub(super) fn apply_colors(config: &mut ThemeConfig, colors: &Map<String, Value>) {
    let slots = &mut config.colors;
    // The dock paints `tab_bar` behind every split. That surface is the note.
    copy(
        colors,
        "editor.background",
        &mut [&mut slots.background, &mut slots.tab_bar],
    );
    copy(colors, "editor.foreground", &mut [&mut slots.foreground]);
    copy(colors, "editorCursor.foreground", &mut [&mut slots.caret]);
    copy(
        colors,
        "editor.selectionBackground",
        &mut [&mut slots.selection],
    );
    copy(colors, "sideBar.background", &mut [&mut slots.sidebar]);
    copy(
        colors,
        "sideBar.foreground",
        &mut [&mut slots.sidebar_foreground],
    );
    copy(colors, "sideBar.border", &mut [&mut slots.sidebar_border]);
    copy(
        colors,
        "list.activeSelectionBackground",
        &mut [
            &mut slots.list_active,
            &mut slots.table_active,
            &mut slots.sidebar_accent,
        ],
    );
    copy(
        colors,
        "list.activeSelectionForeground",
        &mut [&mut slots.sidebar_accent_foreground],
    );
    copy(
        colors,
        "list.hoverBackground",
        &mut [&mut slots.list_hover, &mut slots.table_hover],
    );
    copy(
        colors,
        "list.inactiveSelectionBackground",
        &mut [&mut slots.list_even, &mut slots.table_even],
    );
    copy(
        colors,
        "titleBar.activeBackground",
        &mut [&mut slots.title_bar],
    );
    copy(
        colors,
        "titleBar.border",
        &mut [&mut slots.title_bar_border],
    );
    copy(colors, "statusBar.background", &mut [&mut slots.status_bar]);
    copy(
        colors,
        "statusBar.border",
        &mut [&mut slots.status_bar_border],
    );
    copy(colors, "tab.activeBackground", &mut [&mut slots.tab_active]);
    copy(colors, "tab.inactiveBackground", &mut [&mut slots.tab]);
    copy(
        colors,
        "tab.activeForeground",
        &mut [&mut slots.tab_active_foreground],
    );
    copy(
        colors,
        "tab.inactiveForeground",
        &mut [&mut slots.tab_foreground],
    );
    copy(
        colors,
        "editorGroupHeader.tabsBackground",
        &mut [&mut slots.tab_bar_segmented],
    );
    copy(
        colors,
        "button.background",
        &mut [&mut slots.primary, &mut slots.button_primary],
    );
    copy(
        colors,
        "button.foreground",
        &mut [
            &mut slots.primary_foreground,
            &mut slots.button_primary_foreground,
        ],
    );
    copy(
        colors,
        "button.hoverBackground",
        &mut [&mut slots.primary_hover, &mut slots.button_primary_hover],
    );
    copy(
        colors,
        "button.secondaryBackground",
        &mut [&mut slots.secondary, &mut slots.button_secondary],
    );
    copy(
        colors,
        "button.secondaryForeground",
        &mut [
            &mut slots.secondary_foreground,
            &mut slots.button_secondary_foreground,
        ],
    );
    copy(
        colors,
        "button.secondaryHoverBackground",
        &mut [
            &mut slots.secondary_hover,
            &mut slots.button_secondary_hover,
        ],
    );
    copy_first(
        colors,
        &["focusBorder", "contrastBorder", "list.focusOutline"],
        &mut [&mut slots.ring],
    );
    copy_first(
        colors,
        &["panel.border", "widget.border", "editorGroup.border"],
        &mut [&mut slots.border, &mut slots.window_border],
    );
    copy_first(
        colors,
        &["input.border", "checkbox.border", "dropdown.border"],
        &mut [&mut slots.input],
    );
    copy_first(
        colors,
        &[
            "editorWidget.background",
            "dropdown.background",
            "menu.background",
        ],
        &mut [&mut slots.popover],
    );
    copy_first(
        colors,
        &[
            "editorWidget.foreground",
            "dropdown.foreground",
            "menu.foreground",
        ],
        &mut [&mut slots.popover_foreground],
    );
    copy(colors, "textLink.foreground", &mut [&mut slots.link]);
    copy(
        colors,
        "textLink.activeForeground",
        &mut [&mut slots.link_active],
    );
    copy(
        colors,
        "descriptionForeground",
        &mut [&mut slots.muted_foreground],
    );
    // The window paints `danger` as text and icons. The error fill is too dark for that.
    copy_first(
        colors,
        &["editorError.foreground", "errorForeground"],
        &mut [&mut slots.danger],
    );
    copy_first(
        colors,
        &["editor.background", "button.foreground"],
        &mut [&mut slots.danger_foreground],
    );
    copy_first(
        colors,
        &["editorWarning.foreground"],
        &mut [&mut slots.warning],
    );
    copy_first(
        colors,
        &["editorInfo.foreground", "textLink.foreground"],
        &mut [&mut slots.info],
    );
    copy_first(
        colors,
        &[
            "gitDecoration.addedResourceForeground",
            "terminal.ansiGreen",
        ],
        &mut [&mut slots.success],
    );
    copy_first(
        colors,
        &["menu.selectionBackground", "list.activeSelectionBackground"],
        &mut [&mut slots.accent],
    );
    copy_first(
        colors,
        &[
            "menu.selectionForeground",
            "list.activeSelectionForeground",
            "editor.foreground",
        ],
        &mut [&mut slots.accent_foreground],
    );
    copy_first(
        colors,
        &["input.background", "list.hoverBackground"],
        &mut [&mut slots.muted],
    );
    copy_first(
        colors,
        &[
            "input.background",
            "checkbox.background",
            "list.hoverBackground",
        ],
        &mut [&mut slots.switch],
    );
    copy(colors, "editor.foreground", &mut [&mut slots.switch_thumb]);
    copy_first(
        colors,
        &["textLink.activeForeground", "textLink.foreground"],
        &mut [&mut slots.link_hover],
    );
    copy(
        colors,
        "scrollbarSlider.background",
        &mut [&mut slots.scrollbar_thumb],
    );
    copy(
        colors,
        "scrollbarSlider.hoverBackground",
        &mut [&mut slots.scrollbar_thumb_hover],
    );
}

pub(super) fn copy(
    colors: &Map<String, Value>,
    key: &str,
    slots: &mut [&mut Option<SharedString>],
) {
    copy_first(colors, &[key], slots);
}

/// Use the first color id that parses. Skip a slot that already has a color.
pub(super) fn copy_first(
    colors: &Map<String, Value>,
    keys: &[&str],
    slots: &mut [&mut Option<SharedString>],
) {
    let Some(raw) = keys.iter().find_map(|key| {
        colors
            .get(*key)
            .and_then(Value::as_str)
            .filter(|raw| try_parse_color(raw).is_ok())
    }) else {
        return;
    };
    let value = SharedString::from(raw.to_string());
    for slot in slots {
        if slot.is_none() {
            **slot = Some(value.clone());
        }
    }
}

/// Probe scope, then the kit syntax slots that use that probe.
pub(super) const PROBES: &[(&str, &[&str])] = &[
    ("comment.line", &["comment"]),
    ("comment.block.documentation", &["comment.doc"]),
    ("keyword.control", &["keyword"]),
    ("string.quoted", &["string"]),
    ("constant.character.escape", &["string.escape"]),
    ("string.regexp", &["string.regex"]),
    ("constant.numeric", &["number"]),
    ("constant.language", &["boolean", "constant"]),
    ("entity.name.function", &["function"]),
    ("entity.name.type", &["type"]),
    ("variable", &["variable"]),
    ("variable.language", &["variable.special"]),
    ("variable.other.property", &["property"]),
    ("entity.name.tag", &["tag"]),
    ("entity.other.attribute-name", &["attribute"]),
    ("keyword.operator", &["operator"]),
    ("punctuation", &["punctuation"]),
    ("markup.heading", &["title"]),
    ("markup.italic", &["emphasis"]),
    ("markup.bold", &["emphasis.strong"]),
    ("markup.inline.raw", &["text.literal", "text.code.span"]),
    ("markup.underline.link", &["link_text", "link_uri"]),
];

pub(super) struct TokenRule {
    pub(super) scopes: Vec<String>,
    pub(super) foreground: Option<String>,
    pub(super) font_style: Option<String>,
}
