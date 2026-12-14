# spec-192 — Hunspell dictionary import dialog

The user requested a named dictionary with a language code and two explicit
file selections. Reuse the existing multi-selection menu and modal styling.

- Given the spellchecker menu, when the user chooses **Add dictionary**, then
  a dialog asks for the language name, language code, affix file and word list.
- Given two valid files, when the user adds the dictionary, then the app
  validates the pair with Spellbook, saves the name and normalized code, and
  activates the new dictionary alongside the existing selections.
- Given invalid input or a duplicate code, when the user submits the form,
  then the dialog stays open and shows the error without saving the dictionary.
- Given saved dictionaries from spec-186, when preferences load, then the
  existing selections and sibling file paths remain usable.
- Given active dictionaries in multiple languages, when a word requires an
  affix rule to match, then any active dictionary can recognize it.

Test the public spelling and dictionary settings interfaces with temporary
files, synthetic affix rules and legacy JSON. No listener or deployment smoke
test is needed for this local settings form.

The initial test run failed because named dictionary sources and the settings
format did not exist yet.
