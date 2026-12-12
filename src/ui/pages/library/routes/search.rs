use frizbee::{CaseMatching, Config, Matcher, Pattern};
use gpui::{
    App, Entity, IntoElement, KeyDownEvent, ParentElement, SharedString, Styled, Window, div, px,
};

use crate::ui::components::{
    icons::Icons,
    text_box::{TextBox, TextBoxColors, TextBoxState},
};

pub(crate) fn search_box(
    state: &Entity<TextBoxState>,
    id: &'static str,
    placeholder: &'static str,
    colors: TextBoxColors,
) -> impl IntoElement {
    div().w(px(240.0)).flex_shrink_0().child(
        TextBox::new(state, id, colors)
            .icon(Icons::Search)
            .placeholder(placeholder),
    )
}

pub(crate) fn focus_search_on_shortcut(
    event: &KeyDownEvent,
    state: &Entity<TextBoxState>,
    window: &mut Window,
    cx: &mut App,
) {
    let modifiers = event.keystroke.modifiers;
    let command_f = event.keystroke.key.eq_ignore_ascii_case("f")
        && (modifiers.control || modifiers.platform)
        && !modifiers.alt
        && !modifiers.shift;
    let slash = event.keystroke.key_char.as_deref() == Some("/")
        && !modifiers.control
        && !modifiers.platform
        && !modifiers.alt;

    if command_f || slash {
        state.update(cx, |state, cx| state.focus(window, cx));
        cx.stop_propagation();
    }
}

pub(crate) struct SearchMatcher(Option<Matcher>);

impl SearchMatcher {
    pub(crate) fn new(query: &str) -> Self {
        let patterns = Pattern::parse_query(query)
            .into_iter()
            .map(|pattern| {
                let typo_budget = (pattern.needle.chars().count() / 4).min(u16::MAX as usize);
                pattern.max_typos(Some(typo_budget as u16))
            })
            .collect::<Vec<_>>();
        let matcher = (!patterns.is_empty()).then(|| {
            Matcher::from_patterns(&patterns, &Config::default().casing(CaseMatching::Ignore))
        });

        Self(matcher)
    }

    pub(crate) fn score(&mut self, text: &str) -> Option<u16> {
        self.0.as_mut().map_or(Some(0), |matcher| {
            matcher.match_one(text, 0).map(|result| result.score)
        })
    }

    pub(crate) fn scores<S: AsRef<str>>(&mut self, haystacks: &[S]) -> Vec<Option<u16>> {
        let Some(matcher) = &mut self.0 else {
            return vec![Some(0); haystacks.len()];
        };
        let mut scores = vec![None; haystacks.len()];
        for result in matcher.match_list(haystacks) {
            if let Some(score) = scores.get_mut(result.index as usize) {
                *score = Some(result.score);
            }
        }
        scores
    }

    pub(crate) fn matches(&mut self, text: &str) -> bool {
        self.score(text).is_some()
    }
}

pub(crate) fn rank_by_score<T>(mut matches: Vec<(T, u16)>) -> Vec<T> {
    matches.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    matches.into_iter().map(|(item, _)| item).collect()
}

pub(crate) fn rank_by_fields<T>(
    matcher: &mut SearchMatcher,
    candidates: Vec<(T, Vec<String>)>,
) -> Vec<T> {
    let mut fields = Vec::new();
    let mut spans = Vec::with_capacity(candidates.len());
    for (item, item_fields) in candidates {
        let start = fields.len();
        fields.extend(item_fields);
        spans.push((item, start..fields.len()));
    }

    let scores = matcher.scores(&fields);
    let ranked_items = spans
        .into_iter()
        .filter_map(|(item, range)| {
            let score = range.filter_map(|index| scores[index]).max()?;
            Some((item, score))
        })
        .collect();
    rank_by_score(ranked_items)
}

pub(crate) fn search_value(state: &Entity<TextBoxState>, cx: &gpui::App) -> SharedString {
    state.read(cx).value().into()
}
