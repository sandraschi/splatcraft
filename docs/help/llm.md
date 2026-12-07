# LLM and chat

**Not built yet.** The plan (Tier 9) is a chat dock that can run splatcraft's own functions
for you, with a choice of local models (Ollama, LM Studio, picked from what is installed)
or a cloud provider with your own key.

Until then, agents can already drive everything through the MCP server:
`splatcraft-cli mcp` speaks the Model Context Protocol over stdio, so Claude, Cursor or
another MCP client gets every splatcraft function as a tool, without a separate key here.
Start it with two folders, `--automation-read-root` and `--automation-write-root`: the
agent can open files only inside them and write only inside the write folder. Without both
the server does not start.
