# Bundled Hunspell dictionary data

Every directory contains the unmodified upstream affix data, word list and
license text. The [manifest](manifest.json) records the exact Wooorm Git
revision, upstream directory, published package version, license declaration
and SHA-256 of those files. Some upstream package declarations use older
license identifiers. Consult the accompanying license text for the terms and
copyright notices.

These directories ship as runtime data alongside the desktop binary. Put this
directory beside the binary as `dictionaries/` or install it under
`share/ion-of-notes/dictionaries/` in the binary's installation prefix.
The development build can also locate it in this source checkout.

The user can enable bundled dictionaries in Preferences or Dictionaries.
Custom dictionaries added by the user remain editable and removable.
The desktop spelling engine normalizes a few upstream records in memory to
accept Danish quoted slashes, skip one malformed Galician flag, and repair
Interlingua affix conditions and Latin affix row markers. The source files and
their manifest hashes are preserved.
