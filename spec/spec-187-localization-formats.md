# spec-187 — Localization formats

The three December 14 localization screenshots show separate UI language,
number format, date style, automatic time zone and manual time zone settings.
Use the shared settings rows and opt-in menus.

- Given a saved timestamp, when the user chooses a date style, then the
  desktop presents full, short, numeric or relative dates without changing
  the stored timestamp.
- Given an explicit IANA time zone, when a timestamp is presented, then its
  local date and clock reflect the offset in effect at that instant.
- Given automatic time zone, when the local system offset changes, then
  date formatting follows the device.

Test real timestamps across a DST change and a date boundary. Keep existing
preferences readable. The native editor's bidi limitation is tracked
separately from the browser's text direction capability.
