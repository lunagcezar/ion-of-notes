# spec-188 — Calendar week start

The localization screenshots show a Sunday or Monday week-start preference.
The desktop inline database adds a month calendar alongside Table and Board
so the preference affects a real surface.

- Given a database with dated rows, when Calendar is selected, then rows appear
  on their due day. Editing the due date remains available in Table.
- Given a month that starts on Sunday, when Monday start is enabled, then
  Sunday moves to the last column in its week.
- Given month navigation, when the user goes backward or forward, then the
  day grid changes while preserving the selected week-start preference.

Test the public month projection across a leap month and a year boundary,
then exercise the desktop gate. No listener or persistence smoke is required.
