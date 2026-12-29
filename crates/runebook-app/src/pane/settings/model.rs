use super::setting_short::secret_setting;
use super::*;

pub(super) fn models(
    pane: &EditorPane,
    cx: &App,
    muted: impl Into<gpui_kit::Hsla> + Clone,
    border: impl Into<gpui_kit::Hsla> + Clone,
) -> impl IntoElement {
    let muted = muted.into();
    let border = border.into();
    let inputs = &pane.model_inputs;
    section(
        locale::text("settings.models"),
        locale::text("settings.models.desc"),
        muted,
        border,
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when(pane.model_list_failed, |column| {
                column.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(locale::text("settings.models.load_failed")),
                )
            })
            .child(model_card(
                locale::text("settings.voice"),
                locale::text("settings.voice.desc"),
                muted,
                border,
                stacked_setting(
                    "groq-key-label",
                    locale::text("settings.groq_key"),
                    locale::text("settings.groq_key.desc"),
                    locale::text("settings.groq_key.tip"),
                    muted,
                    secret_setting(&inputs.groq_api_key),
                ),
            ))
            .child(model_card(
                locale::text("settings.research"),
                locale::text("settings.research.desc"),
                muted,
                border,
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(stacked_setting(
                        "openai-key-label",
                        locale::text("settings.openai_key"),
                        locale::text("settings.openai_key.desc"),
                        locale::text("settings.openai_key.tip"),
                        muted,
                        secret_setting(&inputs.openai_api_key),
                    ))
                    .child(stacked_setting(
                        "api-host-label",
                        locale::text("settings.api_host"),
                        locale::text("settings.api_host.desc"),
                        locale::text("settings.api_host.tip"),
                        muted,
                        text_setting(&inputs.openai_base_url),
                    ))
                    .child(stacked_setting(
                        "research-model-label",
                        locale::text("settings.research_model"),
                        locale::text("settings.research_model.desc"),
                        locale::text("settings.research_model.tip"),
                        muted,
                        listed_model_field(
                            &pane.research_model_select,
                            "research-model",
                            &pane.models.openai_model,
                            cx,
                        ),
                    )),
            ))
            .child(model_card(
                locale::text("settings.archivist"),
                locale::text("settings.archivist.desc"),
                muted,
                border,
                stacked_setting(
                    "archivist-model-label",
                    locale::text("settings.archivist_model"),
                    locale::text("settings.archivist_model.desc"),
                    locale::text("settings.archivist_model.tip"),
                    muted,
                    listed_model_field(
                        &pane.archivist_model_select,
                        "archivist-model",
                        &pane.models.archivist_model,
                        cx,
                    ),
                ),
            ))
            .child(stacked_setting(
                "tool-rounds-label",
                locale::text("settings.tool_rounds"),
                locale::text("settings.tool_rounds.desc"),
                locale::text("settings.tool_rounds.tip"),
                muted,
                text_setting(&inputs.tool_rounds),
            )),
    )
}

pub(in super::super) fn section(
    title: &'static str,
    sentence: &'static str,
    muted: impl Into<gpui_kit::Hsla>,
    border: impl Into<gpui_kit::Hsla>,
    body: impl IntoElement,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .pb_2()
                .border_b_1()
                .border_color(border.into())
                .text_base()
                .child(title),
        )
        .child(div().text_sm().text_color(muted.into()).child(sentence))
        .child(body)
}

pub(super) fn model_card(
    title: &'static str,
    sentence: &'static str,
    muted: impl Into<gpui_kit::Hsla>,
    border: impl Into<gpui_kit::Hsla>,
    body: impl IntoElement,
) -> impl IntoElement {
    div()
        .w_full()
        .p_3()
        .flex()
        .flex_col()
        .gap_3()
        .rounded_md()
        .border_1()
        .border_color(border.into())
        .child(div().text_base().child(title))
        .child(div().text_sm().text_color(muted.into()).child(sentence))
        .child(body)
}

pub(super) struct SwitchCopy {
    pub(super) id: &'static str,
    pub(super) label_id: &'static str,
    pub(super) label: &'static str,
    pub(super) sentence: &'static str,
    pub(super) tip: &'static str,
}

pub(super) fn listed_model_field(
    select: &Option<Entity<SelectState<SearchableVec<String>>>>,
    id: &'static str,
    saved: &str,
    cx: &App,
) -> gpui_kit::AnyElement {
    let Some(select) = select else {
        let label = if saved.is_empty() {
            locale::text("settings.model.default").to_string()
        } else {
            saved.to_string()
        };
        return pending_select(id, &label, cx).into_any_element();
    };
    Select::new(select)
        .id(id)
        .w_full()
        .cursor_pointer()
        .search_placeholder(locale::text("settings.model.search"))
        .into_any_element()
}

pub(super) fn theme_field(pane: &EditorPane, cx: &App) -> gpui_kit::AnyElement {
    let Some(select) = pane.theme_select.as_ref() else {
        return pending_select("theme", &pane.theme, cx).into_any_element();
    };
    Select::new(select)
        .id("theme")
        .w_full()
        .cursor_pointer()
        .into_any_element()
}

pub(super) fn microphone_field(pane: &EditorPane, cx: &App) -> gpui_kit::AnyElement {
    let Some(select) = pane.microphone_select.as_ref() else {
        return microphone_loading(cx).into_any_element();
    };
    Select::new(select)
        .id("microphone")
        .w_full()
        .cursor_pointer()
        .into_any_element()
}

pub(super) fn pending_select(id: &'static str, label: &str, cx: &App) -> impl IntoElement {
    let border = cx.theme().border;
    let muted = cx.theme().muted_foreground;
    div()
        .id(id)
        .w_full()
        .h(px(32.))
        .px_2()
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(border)
        .text_base()
        .text_color(muted)
        .child(label.to_string())
}

pub(super) fn microphone_loading(cx: &App) -> impl IntoElement {
    let border = cx.theme().border;
    let muted = cx.theme().muted_foreground;
    div()
        .id("microphone")
        .w_full()
        .h(px(32.))
        .px_2()
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(border)
        .text_base()
        .text_color(muted)
        .child(locale::text("settings.microphone.loading"))
}
