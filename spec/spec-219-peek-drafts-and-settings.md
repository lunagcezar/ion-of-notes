# Spec 219 - Center peek, child drafts, and settings controls

The reported egui panic and the supplied screenshots define the desktop
regressions and the expected interaction.

- Opening the current document in center peek keeps a single interactive
  projection of that document.
- Starting a child page opens an unsaved draft. Dismissing it does not create
  a page or a Trash entry. Confirming creates the child and opens its editor.
- Each sidebar preset has a classification selector. Home stays Default.
  Workspace owners can change the classification of other presets from the
  catalog. New tab sits at the trailing edge of the section heading.
- The AI panel uses standard controls and can discover and select models for
  Ollama, LM Studio, and llama.cpp. The Ollama CLI preference is a switch.
- Add dictionary uses the shared blue pill treatment.

Exercise the same-page peek and the draft dismissal and creation paths in the
desktop preview. Exercise provider requests against a loopback fixture.

The initial UI reproduction triggered egui's layer assertion when the same
editor was drawn behind and within the modal. The provider fixture initially
failed to compile before the provider adapter existed. The loopback fixture
covers discovery and generation without requiring a model installation.
