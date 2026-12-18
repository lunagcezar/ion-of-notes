# Spec 306 — Bundled Hunspell dictionaries

Version the requested Wooorm dictionaries under `vendor/dictionaries`, along
with their original license texts. Record the pinned upstream revision,
package versions, paths and file hashes in the manifest. Ship them as runtime
data beside the desktop binary.

Given a bundled dictionary, when the user opens dictionaries or spell-check
preferences, then they can enable or disable it and its files remain managed
by the distribution. Given a custom dictionary, its edit and removal
actions remain available. Existing saved preferences load unchanged.

Verify the provenance hashes and parse every shipped pair with the real
spelling engine. Test enabling, persisting and reloading a bundled language
and preserve the existing custom dictionary tests.
