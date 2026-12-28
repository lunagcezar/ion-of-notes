# Spec 569 — Composer input and assistant approvals

## Scope and evidence

The supplied input and assistant screenshots and the Notion Help article
describe the reference behavior. [Approval documentation](https://www.notion.com/help/choose-how-notion-agent-asks-for-your-approval)

The existing model adapter generates text. The app owns workspace writes
and performs them through typed actions and its authorized client.

## Acceptance and tests

- Given a comment or assistant composer, when pressing Enter, Shift+Enter or
  Ctrl+Enter, then submit or insert a line break according to device settings.
- Given a proposed assistant action, when the workspace's approval policy
  requires review, then hold the captured action until approved or declined.
- Given a generated answer, when asking the app to save it to the workspace,
  then a typed action creates a page through the existing request interface.
- Given a session change, when a pending action exists, then discard that
  proposal and prevent it from executing in the next workspace.

Test the composer input and approval rules through their shared interfaces.

## Verification

`cargo test --locked --test desktop_composer` passed on Windows. It covers
both Enter modes and all three approval modes for read, write and sensitive
actions. The workspace action offered in chat is saving an answer as a page.
The native Windows screenshot run captured Preferences and the shared
assistant composer in Brazilian Portuguese.
