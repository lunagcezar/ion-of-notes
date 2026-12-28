#![cfg(feature = "desktop")]

use ion_of_notes::ui::{AiActionKind, AiApprovalMode, composer_submits};

#[test]
fn enter_preference_keeps_shift_enter_available_for_line_breaks() {
    use egui::Modifiers;
    assert!(composer_submits(false, Modifiers::NONE));
    assert!(!composer_submits(true, Modifiers::NONE));
    for newline in [false, true] {
        assert!(composer_submits(
            newline,
            Modifiers::CTRL | Modifiers::COMMAND
        ));
        assert!(!composer_submits(newline, Modifiers::SHIFT));
        assert!(!composer_submits(newline, Modifiers::ALT));
    }
}

#[test]
fn assistant_policy_distinguishes_reads_writes_and_risk() {
    use AiActionKind::{Read, Sensitive, Write};
    use AiApprovalMode::{AlwaysAsk, Review, Skip};
    for (mode, expected) in [
        (AlwaysAsk, [false, true, true]),
        (Review, [false, false, true]),
        (Skip, [false, false, false]),
    ] {
        assert_eq!(
            [Read, Write, Sensitive].map(|kind| mode.requires_approval(kind)),
            expected
        );
    }
}
