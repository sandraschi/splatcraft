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

The choice is shared with the other craft apps (`~/.craft/ai_config.json`). Cloud keys go to
the system's credential store (Windows Credential Manager, macOS Keychain, Secret Service on
Linux), not into that file, and are shared by the craft apps too. An environment variable such
as `ANTHROPIC_API_KEY` is used before the stored key. If an older version left a key in the
file as plain text, the page says so in red; **Save selection** moves it.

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

Agents and the command line can also see and change which model is used
(`splatcraft-cli llm status`, `list`, `use`, `evict`, `test`; the tools are `splat_llm_...`).
None of them takes or shows a key. Choosing or unloading an Ollama model affects every program
that uses Ollama on this computer.
