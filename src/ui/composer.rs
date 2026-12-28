//! Keyboard behavior shared by multiline fields with a submit action.

pub fn composer_submits(enter_new_line: bool, modifiers: egui::Modifiers) -> bool {
    !modifiers.shift
        && !modifiers.alt
        && (modifiers.ctrl || modifiers.command || (!enter_new_line && modifiers.is_none()))
}

pub(super) fn composer_return_key(enter_new_line: bool) -> egui::KeyboardShortcut {
    let modifiers = if enter_new_line {
        egui::Modifiers::NONE
    } else {
        egui::Modifiers::SHIFT
    };
    egui::KeyboardShortcut::new(modifiers, egui::Key::Enter)
}

pub(super) fn submit_pressed(response: &egui::Response, enter_new_line: bool) -> bool {
    if !response.has_focus() {
        return false;
    }
    response.ctx.input_mut(|input| {
        let mut submit = false;
        input.events.retain(|event| {
            if let egui::Event::Key {
                key: egui::Key::Enter,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && composer_submits(enter_new_line, *modifiers)
            {
                submit |= !repeat;
                return false;
            }
            true
        });
        submit
    })
}
