# World Labs credits and costs

World Labs Marble turns a prompt, images or a short video into a world. It needs a World
Labs account with **API credits** (bought on platform.worldlabs.ai; web-app credits do not
work for the API).

## Your key

Enter it in Settings > World Labs. It is stored in the operating system's credential store
and never shown again; splatcraft only says whether a key is set. `WORLDLABS_API_KEY` in the
environment wins over the stored key.

## Spend guard

- **Every generation is a dry run** until you confirm it. The dry run shows exactly what
  would be sent and what it costs.
- A **spend cap** (default 4500 credits, Settings > World Labs) stops confirmed submissions
  once splatcraft's own ledger reaches it.
- Every confirmed submission is written to the spend ledger (`marble-ledger.jsonl` in the
  data folder). Check account shows the live balance next to the ledger.

## Sources for prompts

- **Paintings**: a folder with one subfolder per artist; the prompt always names the
  painting and the artist.
- **Plex**: browse your Plex server, cut a clip of up to 60 seconds, generate from the clip.
  Needs your Plex token (`splatcraft-cli secret set plex`).
- **Gallery**: browse and fetch public community worlds without spending anything.
