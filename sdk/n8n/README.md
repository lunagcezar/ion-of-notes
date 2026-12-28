# n8n integration

The example workflow reads the page list from an Ion of Notes server using a
scoped integration token.

1. In Ion of Notes, open browser/profile auth and create an integration token
   with only the scopes the workflow needs, for example `content:read`
   (`POST /api/v2/auth/tokens`). The raw `ion_tok_...` token is shown once.
2. In n8n, create a **Header Auth** credential with header name
   `Authorization` and value `Bearer ion_tok_...`.
3. In n8n choose **Workflows → Import from File** and select
   `ion-of-notes-pages.workflow.json`.
4. Open **List pages**, replace `https://notes.example.com/api/v2/pages` with
   your server URL plus `/api/v2/pages`, and select the credential.
5. Keep the static `Ion-Of-Notes-Version: 2026-11-08` header. Use the
   OpenAPI contract at `GET /api/v2/openapi.json` for the full route list.

Rotate or revoke the token with `DELETE /api/v2/auth/tokens/{id}` when the
workflow changes or is retired. Never paste the session token into n8n; use a
scoped integration token.
