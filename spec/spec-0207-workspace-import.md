# Spec 207 — Workspace imports

Given files or an exported workspace folder, Import converts supported content to pages and resolves the exported parent-child hierarchy. Given a malformed file, a size limit, or an unsupported archive, the workspace remains unchanged. Given a successful import, its page count shows in Completed.

Test scenarios: import Markdown and CSV, round-trip a nested workspace export, and import a compressed archive without extracting entries to disk. Exercise the real workspace API persistence path when publishing the imported pages.
