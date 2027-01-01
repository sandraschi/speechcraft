# Working headless

`speechcraft-mcp.exe` does the same work without a window. It is for scripts, other programs and AI assistants. All options are listed in [Commands](reference/commands.md).

## Open it

The installer puts it next to the app, but not on the PATH. In PowerShell:

```powershell
cd "$env:LOCALAPPDATA\Programs\SpeechCraft"
.\speechcraft-mcp.exe --version
```

## Speak and transcribe

```powershell
.\speechcraft-mcp.exe --say "The build is done."
.\speechcraft-mcp.exe --say "The build is done." --engine local
.\speechcraft-mcp.exe --say "Good evening." --voice Charon --style "deep, slow"
.\speechcraft-mcp.exe transcribe "C:\recordings\note.wav"
```

`transcribe` prints the text, the language and the length as JSON. It needs the models, which you install in the app.

## Check that all is well

```powershell
.\speechcraft-mcp.exe --health
```

This prints what works and what is missing. The exit code is 0 when nothing is missing, otherwise 1, so a script can test it.

## The listener without the app

```powershell
.\speechcraft-mcp.exe listen --mic "Headset" --wake "hey jarvis"
```

It runs until you stop it with Ctrl+C. Run it once by hand first: Windows may ask whether the program may use the microphone.

## The voice service

```powershell
.\speechcraft-mcp.exe --serve
```

This starts a small web service on `127.0.0.1:14132`. Only programs on your own computer can reach it. An example:

```powershell
$body = @{ text = "Hello from a script." } | ConvertTo-Json
Invoke-RestMethod http://127.0.0.1:14132/api/v1/speak -Method Post -Body $body
```

The answer comes when the sentence has been spoken. Add `?wait=false` to the address to continue while it is playing.

## AI assistants (MCP)

An assistant such as Claude Desktop or Cursor can speak, transcribe and edit your timeline through SpeechCraft's 24 tools.

**Claude Desktop:** download the `.mcpb` file from the release page and install it as an extension.

**Other programs:** add this to their MCP settings, with your own user name in the path:

```json
{
  "mcpServers": {
    "speechcraft": {
      "command": "C:\\Users\\YOU\\AppData\\Local\\Programs\\SpeechCraft\\speechcraft-mcp.exe"
    }
  }
}
```

The assistant uses the same keys, voices and models as the app. It never sees the keys themselves.
