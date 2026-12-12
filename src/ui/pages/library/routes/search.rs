use gpui::{Entity, SharedString};

use crate::ui::components::{
    icons::Icons,
    text_box::{TextBox, TextBoxColors, TextBoxState},
};

pub(crate) fn search_box(
    state: &Entity<TextBoxState>,
    id: &'static str,
    placeholder: &'static str,
    colors: TextBoxColors,
) -> TextBox {
    TextBox::new(state, id, colors)
        .icon(Icons::Search)
        .placeholder(placeholder)
}

pub(crate) fn matches_query(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .map(str::to_lowercase)
        .all(|word| is_subsequence(&word, &text))
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut haystack = haystack.chars();
    needle
        .chars()
        .all(|character| haystack.by_ref().any(|candidate| candidate == character))
}

pub(crate) fn search_value(state: &Entity<TextBoxState>, cx: &gpui::App) -> SharedString {
    state.read(cx).value().into()
}
