# Spec 220 - Shared local AI transport

Use the common models and chat completion endpoints for the assistant on
Ollama, LM Studio, and llama.cpp. Preserve the preferred Ollama CLI path and
use native Ollama endpoints for servers missing the compatible routes.
Report whether a Llama executable is present on PATH separately from HTTP
availability.

- Given any of the three HTTP providers, listing and chat use the same client.
- Given an Ollama server that reports the compatible route as missing, use
  the corresponding native endpoint. A model or authorization error does not
  cause the request to run a second time.
- Given a new provider configuration, LM Studio starts at port 1235 for this
  project and Llama App starts at port 9931. Endpoints remain editable.
- Given the current text assistant, use native APIs when a feature needs
  lifecycle management, provider-specific model metadata, or runtime controls.

A loopback integration test covers the request and reply formats for all
three providers and the Ollama compatibility behavior. No installed models
or services are needed.

## When native APIs help

| Provider | Native operations that could support a later feature |
| -------- | ---------------------------------------------------- |
| Ollama | Read model metadata and show which models are resident before sending a prompt. [Running models](https://docs.ollama.com/api/ps) |
| LM Studio | Load, unload, or download models from a model management panel. Native chat can hold server-side state, set context length per request, and report model loading progress. [Native API comparison](https://lmstudio.ai/docs/developer/rest) |
| llama.cpp | Count tokens with the model tokenizer, apply its chat template, or use native infill and slot controls for editor completion. [Native endpoints](https://llama.app/docs/api#native-endpoints) |

Keep chat history owned by the application when conversation history is added.
The compatible message format can carry that history across providers.
Provider-specific operations can be added independently when the UI needs
them. Detect the Llama executables without starting a server or loading a
model. The server's configured endpoint selects which instance serves the
assistant.

The initial port regression failed against the previous prefilled addresses.
The desktop discovers its initial Ollama model in the background through the
same transport used by the provider selector.
