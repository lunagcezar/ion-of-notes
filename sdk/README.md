# Ion of Notes SDKs and integrations

The v2 contract is versioned by the `Ion-Of-Notes-Version` header and
authenticated with `Authorization: Bearer <token>`. Interactive sessions and
scoped integration tokens (`ion_tok_...`, created with
`POST /api/v2/auth/tokens`) use the same header; tokens are limited to their
explicit scopes and should be used for integrations. See
[docs/api-contract.md](../docs/api-contract.md) for routes, errors and
pagination, and `GET /api/v2/openapi.json` for the machine-readable OpenAPI
3.1 contract.

## Clients

- **TypeScript/JavaScript**: `sdk/typescript/ion-of-notes.mjs` is a
  zero-dependency ES module using the standard Fetch API (Node 18+ or
  browsers), with type declarations in `ion-of-notes.d.ts` and package
  metadata in `package.json`.
- **Python**: `sdk/python/ion_of_notes.py` is a standard-library-only Python
  3.9+ client (`urllib.request`), with pagination helpers and typed error
  objects.
- **n8n**: `sdk/n8n/ion-of-notes-pages.workflow.json` and
  `sdk/n8n/README.md` show a Header Auth credential with a scoped token and the
  required version header.

## Quick start

```ts
import { Client } from "./sdk/typescript/ion-of-notes.mjs";

const client = new Client({
  baseUrl: "http://127.0.0.1:8787",
  token: "ion_tok_...",
});
const pages = await client.listPages();
```

```python
from ion_of_notes import Client

client = Client("http://127.0.0.1:8787", token="ion_tok_...")
pages = client.list_pages()
```

For least privilege, create a token with only the needed scopes (for example
`content:read` or `content:write`) and an expiry. Integration tokens cannot
manage other tokens. The TypeScript and Python clients cover the OpenAPI
document endpoint, workspace reads, pages, search, views, databases/data
sources, token lifecycle and opaque E2EE vault upload/download. The vault
endpoints carry only ciphertext envelopes; passphrases and key derivation stay
in the client.
