//! Composable form fields: label + control + helper/error text, and the
//! pure validators that feed them.
//!
//! There is deliberately no form object and no global store: an app owns its
//! field values (usually a [`TextEdit`](crate::TextEdit) per field), runs the
//! validators over the current text, and paints the result with
//! [`field_with`]. Validation is a pure function of the string, so the same
//! helpers serve live inline errors and submit-time checks.

use crate::{El, Theme};
use zelo_core::Live;

/// One validation rule's verdict: `Ok(())` accepts, `Err(message)` rejects
/// with a user-facing sentence.
pub type FieldResult = Result<(), String>;

/// Rejects empty or whitespace-only input.
pub fn required(value: &str) -> FieldResult {
    if value.trim().is_empty() {
        Err("This field is required.".to_owned())
    } else {
        Ok(())
    }
}

/// Rejects input shorter than `min` characters (counted in chars, not bytes).
pub fn min_len(min: usize) -> impl Fn(&str) -> FieldResult {
    move |value: &str| {
        if value.chars().count() < min {
            Err(format!("Use at least {min} characters."))
        } else {
            Ok(())
        }
    }
}

/// Rejects input longer than `max` characters (counted in chars, not bytes).
pub fn max_len(max: usize) -> impl Fn(&str) -> FieldResult {
    move |value: &str| {
        if value.chars().count() > max {
            Err(format!("Use at most {max} characters."))
        } else {
            Ok(())
        }
    }
}

/// A deliberately small email sanity check: exactly one `@`, a non-empty
/// local part, no whitespace, and a dotted domain whose final label has at
/// least two characters. This catches typos, not deliverability.
pub fn email_basic(value: &str) -> FieldResult {
    let invalid = || Err("Enter a valid email address.".to_owned());
    if value.chars().any(char::is_whitespace) {
        return invalid();
    }
    let mut parts = value.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return invalid();
    };
    if local.is_empty() {
        return invalid();
    }
    let mut labels = domain.rsplit('.');
    let Some(tld) = labels.next() else {
        return invalid();
    };
    if tld.chars().count() < 2 || labels.next().is_none() || domain.split('.').any(str::is_empty) {
        return invalid();
    }
    Ok(())
}

/// Runs `rules` in order and returns the first failure's message, if any.
///
/// ```ignore
/// let min3 = min_len(3);
/// let error = first_error(&text, &[&required, &min3]);
/// ```
#[must_use]
pub fn first_error(value: &str, rules: &[&dyn Fn(&str) -> FieldResult]) -> Option<String> {
    rules.iter().find_map(|rule| rule(value).err())
}

/// Shared form-column width for `available` logical pixels of container
/// width (Phase 4, C1): the column stretches to the container but never
/// past [`Theme::field_max_w`], and shrinks to fit a narrow container
/// (320px windows included). Non-finite `available` reads as the cap.
/// Callers pin every field in a form to this one width (on the
/// `field_with` wrapper, or on a bare control) so the column lines up
/// instead of sizing to each placeholder; a caller that needs a
/// different width sets `.w(..)` itself, as the reference app does.
#[must_use]
pub fn field_column_width(theme: &Theme, available: f32) -> f32 {
    if available.is_finite() {
        available.min(theme.field_max_w).max(0.0)
    } else {
        theme.field_max_w
    }
}

/// [`field_with`] pinned to a definite column width (Phase 4, C1): the
/// wrapper takes `width` and the control inside stretches to it, so a
/// stack of fields shares one left and right edge. Build `width` with
/// [`field_column_width`] for the shared-column policy.
#[must_use]
#[track_caller]
pub fn field_with_width(
    theme: &Theme,
    label: &str,
    mark_required: bool,
    control: El,
    helper: Option<&str>,
    error: Option<&str>,
    width: f32,
) -> El {
    field_with(theme, label, mark_required, control, helper, error).w(width)
}

/// A labelled control: the label line above `control`, with the field label
/// applied as the control's accessible name.
#[must_use]
#[track_caller]
pub fn field(theme: &Theme, label: &str, control: El) -> El {
    field_with(theme, label, false, control, None, None)
}

/// [`field`] with a required marker, helper text, and an error message.
///
/// Layout is a label row, the control, then exactly one of error (danger
/// colour, announced as `{label}: {message}`) or helper text (muted). The
/// control's own accessible label is set to `label`, so assistive technology
/// names the control by the same words the sighted user reads.
#[must_use]
#[track_caller]
pub fn field_with(
    theme: &Theme,
    label: &str,
    mark_required: bool,
    control: El,
    helper: Option<&str>,
    error: Option<&str>,
) -> El {
    let mut label_row = crate::row()
        .gap(theme.space_xs)
        .align(zelo_core::AlignItems::Center)
        .align_self(zelo_core::AlignSelf::Start)
        .child(
            crate::text(label.to_owned())
                .font_size(theme.font_sm)
                .font_weight(zelo_core::FontWeight::Medium)
                .fg(theme.text_secondary),
        );
    if mark_required {
        label_row = label_row.child(
            crate::text("*")
                .font_size(theme.font_sm)
                .font_weight(zelo_core::FontWeight::Bold)
                .fg(theme.danger)
                .label(format!("{label} (required)")),
        );
    }
    let mut control = control.label(label.to_owned());
    if mark_required {
        control = control.required(true);
    }
    if let Some(error) = error {
        // The control is already built (TextEdit/Select); override its
        // resting hairline with the danger token so invalid reads at a glance.
        control = control
            .invalid(true)
            .description(error.to_owned())
            .border(theme.border_hairline, theme.danger);
    } else if let Some(helper) = helper {
        // Helper text is the control's description too (T28e), exactly
        // like error text — screen readers announce it with the field.
        control = control.description(helper.to_owned());
    }
    let mut column = crate::col()
        .gap(theme.space_xs)
        .align_self(zelo_core::AlignSelf::Start)
        .children([label_row, control]);
    if let Some(error) = error {
        column = column.child(
            crate::text(error.to_owned())
                .font_size(theme.font_xs)
                .fg(theme.danger)
                .live(Live::Polite)
                .label(format!("{label}: {error}")),
        );
    } else if let Some(helper) = helper {
        column = column.child(
            crate::text(helper.to_owned())
                .font_size(theme.font_xs)
                .fg(theme.text_muted),
        );
    }
    column
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::button;
    use zelo_core::{Arena, Size, compute_layout};

    #[test]
    fn validators_accept_and_reject_as_documented() {
        assert!(required("x").is_ok());
        assert!(required("  ").is_err());
        assert!(required("").is_err());

        let min3 = min_len(3);
        assert!(min3("ab").is_err());
        assert!(min3("abc").is_ok());
        assert!(min3("héllo").is_ok(), "chars, not bytes");

        let max2 = max_len(2);
        assert!(max2("hé").is_ok());
        assert!(max2("hél").is_err());

        assert!(email_basic("a@b.co").is_ok());
        assert!(email_basic("first.last@sub.example.org").is_ok());
        assert!(email_basic("no-at.example.com").is_err());
        assert!(email_basic("a@@b.co").is_err());
        assert!(email_basic("@b.co").is_err());
        assert!(email_basic("a@b").is_err());
        assert!(email_basic("a@b.c").is_err(), "one-char TLD rejected");
        assert!(email_basic("a b@c.co").is_err());
        assert!(
            email_basic("a@b..co").is_err(),
            "empty domain label rejected"
        );

        let rules: [&dyn Fn(&str) -> FieldResult; 2] = [&required, &min3];
        assert_eq!(
            first_error("", &rules).as_deref(),
            Some("This field is required.")
        );
        assert_eq!(
            first_error("ab", &rules).as_deref(),
            Some("Use at least 3 characters.")
        );
        assert_eq!(first_error("abc", &rules), None);
    }

    #[test]
    fn field_links_label_error_and_control_at_every_width() -> Result<(), Box<dyn std::error::Error>>
    {
        let theme = Theme::dark();
        for width in [320.0_f32, 800.0, 1280.0] {
            let el = field_with(
                &theme,
                "Email",
                true,
                button("Go"),
                Some("We never share your address."),
                Some("Enter a valid email address."),
            );
            let mut arena = Arena::new();
            let root = el.w(width).mount(&mut arena)?;
            compute_layout(&mut arena, root, Size::new(width, 400.0))?;
            let root_node = arena.get(root).ok_or("root mounted")?;
            assert!(
                root_node.bounds.right() <= width + 0.5,
                "field fits {width}px, right edge {}",
                root_node.bounds.right()
            );
            // The control carries the field label as its accessible name.
            let control = arena
                .iter()
                .find(|(_, node)| {
                    node.label.as_deref() == Some("Email")
                        && node.role == zelo_core::SemanticRole::Button
                })
                .ok_or("labelled control present")?;
            assert_eq!(control.1.role, zelo_core::SemanticRole::Button);
            assert!(control.1.invalid, "error marks the control invalid");
            assert!(control.1.required, "required marker reaches the control");
            assert_eq!(
                control.1.description.as_deref(),
                Some("Enter a valid email address."),
                "the error text is linked as the control's description"
            );
            // The error paints in the danger token and names its field.
            let error = arena
                .iter()
                .find(|(_, node)| {
                    node.label.as_deref() == Some("Email: Enter a valid email address.")
                })
                .ok_or("error node present")?;
            assert_eq!(error.1.fg_color, Some(theme.danger));
            assert_eq!(
                error.1.live,
                Some(Live::Polite),
                "inline errors are a polite live region"
            );
            // Error replaces helper text.
            assert!(
                arena
                    .iter()
                    .all(|(_, node)| node.text.as_deref() != Some("We never share your address.")),
                "helper text is suppressed while an error shows"
            );
        }
        Ok(())
    }

    #[test]
    fn field_without_error_shows_helper_text() -> Result<(), Box<dyn std::error::Error>> {
        let theme = Theme::dark();
        let el = field_with(
            &theme,
            "Name",
            false,
            button("Go"),
            Some("As on your passport."),
            None,
        );
        let mut arena = Arena::new();
        let root = el.mount(&mut arena)?;
        let helper = arena
            .iter()
            .find(|(_, node)| node.text.as_deref() == Some("As on your passport."))
            .ok_or("helper node present")?;
        assert_eq!(helper.1.fg_color, Some(theme.text_muted));
        let control = arena
            .iter()
            .find(|(_, node)| {
                node.label.as_deref() == Some("Name")
                    && node.role == zelo_core::SemanticRole::Button
            })
            .ok_or("labelled control present")?;
        assert!(!control.1.invalid, "no error, no invalid state");
        assert!(!control.1.required, "unmarked fields are not required");
        // Helper text links as the description, like error text (T28e).
        assert_eq!(
            control.1.description.as_deref(),
            Some("As on your passport.")
        );
        let _ = root;
        Ok(())
    }
}

#[cfg(test)]
mod toast_live_tests {
    use crate::toast;
    use zelo_core::Arena;

    #[test]
    fn toast_pill_is_a_polite_live_region() -> Result<(), Box<dyn std::error::Error>> {
        let theme = crate::Theme::dark();
        let mut arena = Arena::new();
        toast(&theme, "Saved").mount(&mut arena)?;
        let pill = arena
            .iter()
            .find(|(_, node)| node.label.as_deref() == Some("Dismiss toast"))
            .ok_or("toast pill mounted")?;
        assert_eq!(pill.1.live, Some(zelo_core::Live::Polite));
        Ok(())
    }
}
