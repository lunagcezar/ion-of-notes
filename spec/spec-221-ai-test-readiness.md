# Spec 221 - AI test readiness and response progress

- A model must appear in the active provider's latest discovery results before
  the desktop can send a test question. An empty list shows an explanation
  instead of a text field.
- The test area shows when the assistant is preparing the request, waiting for
  a model to load, or generating its answer. Loading is reported when the
  provider exposes it, and the first streamed content confirms generation.
- A cold model can take longer than the former 20-second desktop limit.
  Use bounded transport deadlines that leave time for loading and surface the
  transport's actual result in the test area.

Integration tests cover empty and stale model selections, known loading status
from a loopback provider, and progress while consuming a streamed reply. The
loopback fixture needs no external model or service installation.


## Acceptance criteria

- Given an empty catalog or a stale selection, when discovery completes, then
  the test button requires a valid selection and an empty catalog shows a message.
- Given a cold model, when the provider reports its state, then the test area
  shows loading and waits for the configured provider budget.
- Given a streamed reply, when content arrives, then the test area reports
  generation, and a truncated stream produces an error.

## Verification plan

1. Check model selection against the latest discovery results.
2. Simulate the provider health and streaming endpoints on loopback.
3. Run the Ollama and locale integration tests and the desktop test suite.

The first test run failed to compile because model readiness and progress
methods were missing. The loopback fixtures exercise the actual HTTP transport
and close each connection after use.
