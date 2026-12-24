# SpeechCraft onboarding

First run on a new Windows machine, in order. Each step says how to check it worked.

## 1. Install

Download `speechcraft-0.4.0-setup.exe` from the
[latest release](https://github.com/sandraschi/speechcraft/releases/latest) and run it (unsigned:
SmartScreen may ask, "More info", then "Run anyway"). Then start SpeechCraft from the Start Menu.
The installer does not put `speechcraft-mcp` on the PATH; it is in
`%LOCALAPPDATA%\Programs\SpeechCraft`. Or, from the repository:

Tell Claude, Cursor, Antigravity or OpenCode: **Install speechcraft from github sandraschi.**
Or run `scripts\install-craft.ps1` (see README, Install).

Check: `speechcraft-mcp --version` prints a version.

## 2. Local models (once, about 900 MB)

In the app: Local Listener, "Install All Models". The Voiceprint Vault and the "Live text" row
offer their own models the same way. From the repository, with PowerShell:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\fetch-models.ps1
speechcraft-mcp models
```

Models go to `%LOCALAPPDATA%\speechcraft\models`, or to `SPEECHCRAFT_MODELS` if you set it.

Check: `models` shows `true` for wake, vad, parakeet and sense_voice. Then a file test, which
needs no microphone:

```powershell
speechcraft-mcp transcribe "$env:LOCALAPPDATA\speechcraft\models\sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8\test_wavs\de.wav"
```

It should print `Alles hat ein Ende, nur die Wurst hat zwei.`

## 3. Gemini key (optional: spoken replies, Gemini TTS and Gemini Live)

```powershell
speechcraft-mcp --set-gemini-key      # paste the key, Enter; stored in Windows Credential Manager
```

Without a key the listener still works; it just cannot speak its greeting and replies.
(Since 2026-12-24 an offline voice can speak instead: `.\scripts\fetch-models.ps1 -Only voice-en`,
about 71 MB with its lexicon, then `speechcraft-mcp --say "hello" --engine local`. English only.)

Optional Fish Audio key for the second live provider (`provider: "fish"`, Realtime1-Mini):

```powershell
speechcraft-mcp --set-fish-key       # or set FISH_API_KEY; stored as speechcraft/fish
speechcraft-mcp live-try --provider fish --seconds 30
```

## 4. Microphone permission (do this at the computer, not remotely)

Windows decides per app whether it may use the microphone. A program that is not allowed yet
does not get an error: opening the microphone just **waits**. SpeechCraft gives up after the
open timeout (15 s by default, `SPEECHCRAFT_MIC_OPEN_TIMEOUT_S` overrides, 1..=60) and reports:

> Mikrofon ... oeffnet nicht (von anderer App belegt?)

That message usually means "not allowed", not "busy". After a timeout that microphone is
skipped for 2 minutes, then tried again; if the open finishes late it is usable at once.

Do this while sitting at the computer, because Windows may show a prompt that must be clicked:

1. Settings > Privacy & security > Microphone: **Microphone access** on, **Let apps access your
   microphone** on, **Let desktop apps access your microphone** on.
2. Run the microphone check from a normal terminal on the desktop:

   ```powershell
   speechcraft-mcp listen --mic "<part of your mic name>" --router http://127.0.0.1:1/api/voice/intent --no-replies
   ```

   The dead router address means nothing you say is sent anywhere. If Windows asks whether
   SpeechCraft may use the microphone, allow it. A JSON line with `"event":"started"` and your
   microphone's name means it works; stop it with Ctrl+C.
3. The permission belongs to the **program file at its path**. The installed
   `speechcraft-mcp.exe` and a developer build in `target\release` are two different programs to
   Windows; allow the one you will actually run (the service runs the installed one).

If it is slow or fails, `cargo run -p speechcraft-dsp --example mic_probe -- "<mic name>"`
(from the repo) prints each step of opening the microphone; a delay after `config` is
`IAudioClient::Initialize`. `SPEECHCRAFT_MIC_OPEN_TIMEOUT_S=20` gives slow devices more time.

Measured on Goliath (Windows Insider Dev build 29716, 2026-12-18): the first microphone open
after boot took about 8 s in `IAudioClient::Initialize`, later opens under 100 ms. On build
29704 (2026-12-07) every new Rust binary hung there while Python's PortAudio opened the same
microphone; the per-app prompt above is the most likely cause for that earlier behaviour and
was not confirmed at the desk. The live audio timeout now defaults to 15 s and retries a
timed-out microphone after 2 minutes, so a cold audio stack does not block a live session.

## 5. Always-on listener as a service (optional)

Only after step 4 works at the desktop:

```powershell
# elevated PowerShell
powershell -File scripts\install-listener-service.ps1 -User ".\<your account>"
```

Use `-User`. A service under LocalSystem runs in a background session where nobody can answer a
microphone prompt, and it does not share your desktop's microphone permission. The script asks
for the account password itself and hands it to nssm; it is not stored or shown anywhere else.

Check: `Get-Service speechcraft-listener` is Running and
`%ProgramData%\speechcraft\logs\listener.out.log` has a `"started"` line with your microphone.

Settings: `speechcraft-mcp listen --print-config > listen.json`, edit (wake phrases, emergency
phrases, speaker, greeting, engine, mic), then rerun the install script with `-Config listen.json`.

## 6. Voice bus

The listener sends commands to fleet-agent (`http://127.0.0.1:10996/api/voice/intent`). Check:
`Invoke-WebRequest http://127.0.0.1:10996/api/health` answers. Without fleet-agent the listener
still runs and says "Sorry. voice bus not reachable".

Emergency phrases (default "stop all robots") need no wake phrase. What they stop is decided by
fleet-agent's voice registry, not by SpeechCraft; check that the registry really maps the phrase
before relying on it.
