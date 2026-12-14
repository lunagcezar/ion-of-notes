# spec-186 — Multilingual spellcheck

The December 14 screenshots show a scrollable dictionary menu with multiple
checked options. Keep the independent interface-language selector and use the
project's existing settings row and popup style.

- Given local Hunspell-format dictionaries, when the user selects more than
  one in Preferences, then a word accepted by any selected dictionary is
  accepted. Changes are saved per desktop installation.
- Given an editable prose block, when its text contains an unrecognized word,
  then the desktop highlights its range and provides a replacement on request.
- Given an unavailable dictionary file, when Preferences loads, then the app
  shows the load error and keeps any other active dictionaries usable.

Test the public spelling engine with small synthetic dictionaries before
implementation. Run the desktop gate. No listener is required.
