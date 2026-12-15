# Spec 206 — Workspace settings

Given a workspace administrator, General exposes workspace identity, a searchable landing-page picker, digest policy, sidebar shortcuts, allowed email domains, content export, directory preferences, workspace ID and a name challenge for local deletion. Server registrations still require an invitation. Remote workspace lifecycle is managed by the server operator.
Given People settings, choosing Guests, Members or Groups shows the corresponding roster. Workspace groups are stored in settings.
Given an older workspace, new fields use defaults that preserve existing behavior.

Test scenarios: verify settings search routes workspace options, domain matching is exact and case-insensitive, and disabled digest policy stops claims. Existing local catalog and HTTP registration tests cover the persistence and registration paths.
