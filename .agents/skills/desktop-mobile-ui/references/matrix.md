# Interaction matrix

| Fixture | Desktop | Mobile | Assert |
| --- | --- | --- | --- |
| Edit a long translated title | Tab, paste, Escape | IME composition, keyboard dismissal | No clipped actions, accidental submit or lost draft |
| Reorder a list | Pointer drag and keyboard action | Touch drag and accessible move action | Stable focus, identity and persisted order |
| Save under delay | Double click, resize, close | Double tap, pause, resume | One submission, clear outcome, recovery after failure |
| Modal over scrolling content | Escape then Tab | System back and rotation | Background input blocked, focus restored |

For immediate-mode UIs verify repeated frames do not spawn repeated effects. Capture the state after an actual interaction, then test it again after reopening.
