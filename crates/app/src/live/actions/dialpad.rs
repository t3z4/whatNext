//! The dialpad number rules shared by the new-chat panel,
//! the calls dial sheet, and the new-contact form.

/// The E.164 ceiling, in digits: the dialpad stops taking
/// digits there, and a pasted number past it cannot submit.
pub(crate) const MAX_PHONE_DIGITS: usize = 15;

/// One dialpad key press: a digit appends (until the
/// ceiling), `+` leads only, `<` backspaces. Pure over the
/// string so the keypad is testable without a frame.
pub(crate) fn dialpad_press(phone: &mut String, key: &str) {
    match key {
        "<" => {
            phone.pop();
        }
        "+" => {
            if phone.is_empty() {
                phone.push('+');
            }
        }
        digit
            if digit.len() == 1
                && digit.bytes().all(|b| b.is_ascii_digit())
                && phone.chars().filter(char::is_ascii_digit).count() < MAX_PHONE_DIGITS =>
        {
            phone.push_str(digit);
        }
        _ => {}
    }
}

/// Whether the typed number may start a chat: seven to
/// fifteen digits, formatting aside. The Enter confirm,
/// the form handoff, and the Save gate share this range.
pub(crate) fn dialpad_can_submit(phone: &str) -> bool {
    (7..=MAX_PHONE_DIGITS).contains(&phone.chars().filter(char::is_ascii_digit).count())
}
