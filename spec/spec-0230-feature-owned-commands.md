# Spec 230 - Feature-owned desktop commands

The desktop routes feature commands through typed command families. Search,
AI assistant, and server connection handlers own the definitions and
exhaustive matching for their inputs. The shell retains cross-feature edit
flush and page-lock policy.

## Acceptance criteria

- Given a feature-owned command, when the shell routes it, then the handler
  receives only commands from that feature.
- Given changes to the command set, then adding a feature command requires
  handling it in the feature's exhaustive match.
- Given a pending edit, when connecting or disconnecting, then the normal
  flush policy applies before the session command.

## Verification

Check the command interface architecture and run the existing shortcut,
desktop search, AI, and session tests.

The architecture test first failed because the root command enumerated each
feature action individually.
