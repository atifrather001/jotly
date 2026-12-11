# Save notes to Jotly from Claude

Jotly can be added to **Claude Desktop** as a connector. Then you can ask
Claude to save things straight into Jotly, for example:

- "Save this summary to Jotly."
- "Put these meeting notes in my **Work** notebook in Jotly, tagged *meetings*."
- "Which notebooks do I have in Jotly?"
- "Save this whole chat to Jotly."

When you ask Claude to save a chat or an answer, it saves the full text, word
for word. Ask for "a summary" if you want a short version instead. Long chats
are fine: there is no practical size limit.

Claude writes the note in Markdown, and Jotly turns it into a normal note with
headings, lists, tables, links and code. The note shows up in Jotly right away.

## Set it up (once)

1. Install **Claude Desktop** from [claude.ai/download](https://claude.ai/download)
   and sign in, if you haven't already.
2. Open **Jotly** → **Settings** (gear, top right) → **Claude**.
3. Click **Add Jotly to Claude Desktop**.
4. **Quit Claude Desktop completely** and open it again (on a Mac: Claude menu
   → Quit Claude; on Windows: right-click the Claude icon near the clock →
   Quit). Closing the window is not enough.
5. In a new chat in Claude Desktop, click the **+** / tools button under the
   message box: you should see **jotly** in the list of connectors.

That's it. Ask Claude to save something to Jotly. The first time, Claude asks
whether it may use Jotly's tools: choose **Always allow** if you don't want to
be asked again.

**Jotly must be open** (it can be minimised or in the menu bar / tray) while
Claude saves a note. If it isn't, Claude tells you to open it.

On a Mac, keep Jotly in your **Applications** folder. If you move or reinstall
Jotly somewhere else, click **Connect again** in Settings → Claude.

## What Claude can do in Jotly

| Tool | What it does |
|------|--------------|
| `save_note` | Makes a new note with a title and Markdown content. Optional: a notebook (by name), tags, and making a new notebook when you ask for one. |
| `list_notebooks` | Lists your notebooks so Claude can pick the right one. |

Claude can only **add** notes. It can't read, change or delete your existing
notes.

## Manual setup

If the button doesn't work for you, click **Manual setup** in Settings →
Claude and copy the text it shows. Quit Claude Desktop, open the settings file
that Jotly names there, paste the `jotly` entry inside `"mcpServers"`, save
the file and open Claude Desktop again.

On Windows, newer Claude Desktop versions (19.x and later) read their settings
from `%LOCALAPPDATA%\Claude-Data\claude_…\claude_desktop_config.json`; Claude's
**Settings → Desktop app → Extensions → Edit config** opens it, and the jotly
entry then shows under **Local MCP servers** on that page. Older versions, a
Windows app package, read theirs from
`%LOCALAPPDATA%\Packages\Claude_…\LocalCache\Roaming\Claude\claude_desktop_config.json`,
not from `%APPDATA%\Claude`. Claude's own **Edit Config** button can open the
other file, so use the path Jotly shows. Jotly's button writes both. The entry looks like this (your path will
be different; Jotly shows the right one):

```json
{
  "mcpServers": {
    "jotly": {
      "command": "/Applications/Jotly by NexaSecureAI.app/Contents/MacOS/jotly-desktop",
      "args": ["--mcp"]
    }
  }
}
```

When Jotly changes Claude's settings file, it keeps the old one next to it as
`claude_desktop_config.json.jotly-backup`.

## Troubleshooting

- **Claude doesn't list jotly:** in Jotly click **Connect again** in Settings
  → Claude, then quit Claude Desktop fully and reopen it. Settings → Claude in
  Jotly shows when Claude last started Jotly, and **Claude's log for Jotly**
  shows Claude's own error messages, if any.
- **Claude saved a short summary instead of the whole chat:** ask "save the
  full chat to Jotly, word for word".
- **"Jotly isn't open":** open the Jotly app and ask again.
- **"There is no notebook named …":** Claude tells you the notebooks that
  exist; ask again with one of those names, or ask Claude to make a new
  notebook.

## How it works (for the curious)

Claude Desktop starts Jotly's app file with `--mcp`. In that mode Jotly opens
no window; it speaks the Model Context Protocol with Claude and passes each
note to the running Jotly app through the same local channel the web clipper
uses (`127.0.0.1`, with the private token in `clipper.json`). Nothing is
reachable from the network, and web pages can't use this channel.

## ChatGPT

ChatGPT can only use connectors that are on the internet, not apps on your
computer, so it needs a different setup. That is planned separately.
