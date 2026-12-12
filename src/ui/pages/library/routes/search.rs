use frizbee::{CaseMatching, Config, Matcher, Pattern};
use gpui::{Entity, IntoElement, ParentElement, SharedString, Styled, div, px};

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
    matches.sort_by(|left, right| right.1.cmp(&left.1));
    matches.into_iter().map(|(item, _)| item).collect()
}

pub(crate) fn rank_by_fields<T>(
    matcher: &mut SearchMatcher,
    candidates: Vec<(T, Vec<String>)>,
) -> Vec<T> {
    let mut fields = Vec::new();
    let mut field_ranges = Vec::with_capacity(candidates.len());
    for (item, item_fields) in candidates {
        let start = fields.len();
        fields.extend(item_fields);
        field_ranges.push((item, start..fields.len()));
    }

    let scores = matcher.scores(&fields);
    let matches = field_ranges
        .into_iter()
        .filter_map(|(item, range)| {
            let score = range.filter_map(|index| scores[index]).max()?;
            Some((item, score))
        })
        .collect();
    rank_by_score(matches)
}

pub(crate) fn search_value(state: &Entity<TextBoxState>, cx: &gpui::App) -> SharedString {
    state.read(cx).value().into()
}
