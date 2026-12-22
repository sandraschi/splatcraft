# LLM and chat

The chat dock (**Ctrl+J**, or Window > Chat) answers questions about your splats and runs
splatcraft for you: "how many splats are in this file?", "remove the faint ones", "render it
from the left". It knows splatcraft's tools, the file you have open and the camera.

## Set it up

Open **Settings > LLM**, pick a provider, press **Refresh models**, click a model and press
**Save selection**. **Test connection** sends one short message.

- **Local:** Ollama or LM Studio. Free, and nothing leaves this computer. Pick a model that
  can call tools. Saving an Ollama model unloads other Ollama models from the GPU.
- **Cloud:** OpenAI, Anthropic, DeepSeek, Meta, OpenRouter or your own endpoint, with your
  own key. The dock shows a warning, and asks once before the first message.

The choice is shared with the other craft apps (`~/.craft/ai_config.json`). Cloud keys typed
here are saved in that file **as plain text**. To avoid that, leave the field empty and set
the provider's environment variable, for example `ANTHROPIC_API_KEY`. The World Labs key is
not affected; it stays in the system's credential store.

## What it may do

- **Reading runs by itself:** inspect a file, list the library, plan a job, check the balance.
- **Everything else asks first.** A card shows the tool and its arguments; choose **Allow
  once** or **Deny**. There is no "always allow".
- **Paid World Labs generations** say so on the card. Without your click nothing is spent.
- Tools run in the background, so the window stays usable. Esc stops waiting; a tool that has
  already started still finishes.
- At most six rounds of tools per message.

**View prompt** shows exactly what is sent. Your own standing instructions and the switch for
transcripts are at the bottom of Settings > LLM. On Windows, transcripts are in
`AppData\Local\splatcraft\chat`; on Linux and macOS none are written yet.

A small local model makes mistakes. Read the card before you allow a call.

## Agents

Agents can drive everything through the MCP server:
`splatcraft-cli mcp` speaks the Model Context Protocol over stdio, so Claude, Cursor or
another MCP client gets every splatcraft function as a tool, without a separate key here.
Start it with two folders, `--automation-read-root` and `--automation-write-root`: the
agent can open files only inside them and write only inside the write folder. Without both
the server does not start.
