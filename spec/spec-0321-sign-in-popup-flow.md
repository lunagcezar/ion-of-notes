# Spec 321 - Sign-in popup after logout

Signing out from a workspace returns to the sign-in popup with the local,
self-hosted and anonymous choices instead of opening Settings > Server.

- Given the sign-in popup, when the self-hosted choice is activated, then open
  a server popup with a server URL input and a Continue confirmation. Back
  returns to the sign-in choices.
- Given a confirmed server address, when Continue is activated, then open a
  credentials popup for that server. Connect signs in there; Back returns to
  the server popup.
- Given a failed connection or invalid address in the popup, then show the
  status inside the popup and keep the settings window closed. A successful
  connection closes the popup and opens the workspace.
- Settings > Server remains available for manual connection changes.

Drive the logout action and both popup steps through the desktop frame, and
cover the first-run choice returning from the server popup.
