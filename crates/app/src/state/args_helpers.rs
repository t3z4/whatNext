//! QA seed helpers split from `args.rs` for its size fence.

/// The `--custom-theme` QA seed: an enabled theme in the
/// named accent, or the gradient example, for captures.
pub(super) fn parse_custom_theme_seed(v: &str) -> Option<core::theme::CustomTheme> {
    use core::theme::{AccentChoice, CustomTheme};
    let accent = match v {
        "green" => AccentChoice::Green,
        "blue" => AccentChoice::Blue,
        "purple" => AccentChoice::Purple,
        "orange" => AccentChoice::Orange,
        "pink" => AccentChoice::Pink,
        "gradient" => {
            return Some(CustomTheme {
                enabled: true,
                gradient_enabled: true,
                gradient_from: "#7C3AED".to_owned(),
                gradient_to: "#DB2777".to_owned(),
                radius_scale_x100: 150,
                ..CustomTheme::default()
            });
        }
        _ => return None,
    };
    Some(CustomTheme { enabled: true, accent, ..CustomTheme::default() })
}

/// One QA state word from the next argv entry, when it is
/// one of the states the hook knows. Unknown words seed
/// nothing, like every QA hook.
pub(super) fn qa_state<'a>(value: Option<&String>, known: &[&'a str]) -> Option<&'a str> {
    value.and_then(|v| known.iter().copied().find(|state| *state == v.as_str()))
}
