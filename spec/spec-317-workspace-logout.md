# Spec 317 — Workspace logout

Given an open workspace, when the workspace menu's Log out action
completes, return to the server sign-in screen. Closing that screen should
show the startup workspace choices. Keep the separate Disconnect action
in Server settings as the way to return directly to local storage.

Wait for the existing save barrier before departing. Forget the remembered
session and ask the server to revoke the old remote session off the UI thread.
Preserve saved local data for the next explicit selection.

Exercise the workspace menu in a fresh desktop fixture and verify that
logout opens Server settings and leaves the previous workspace.
In a loopback HTTP test, verify that a token issued at sign-in can read
the workspace until logout revokes it.
