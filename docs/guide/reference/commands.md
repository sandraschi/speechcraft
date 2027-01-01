# Commands

## The app: speechcraft.exe

| Option | What it does |
|---|---|
| `--screen NAME` | Opens on one screen: `welcome`, `dashboard`, `live`, `listener`, `cockpit`, `prosody`, `timeline`, `vault`, `llm`, `settings` or `help` |
| `--version` | Prints the version |

## The command line: speechcraft-mcp.exe

Started without an option, or with `--mcp`, it waits for an MCP client.

| Option | What it does |
|---|---|
| `--say TEXT` | Speaks the text |
| `--voice NAME` | With `--say`: a Gemini voice, such as `Kore` |
| `--style TEXT` | With `--say`: the delivery, Gemini only |
| `--engine NAME` | With `--say`: `gemini` or `local` |
| `--serve` | Starts the voice service |
| `--control PORT` | With `--serve`: another port than 14132 |
| `--live-mic NAME` | With `--serve`: microphone for live sessions |
| `--health` | Reports what works and what is missing |
| `--deep` | With `--health`: also checks the voice bus |
| `--list-devices` | Lists the audio devices |
| `--set-gemini-key` | Reads a Gemini key and stores it; an empty line removes it |
| `--set-fish-key` | The same for Fish Audio |

| Command | What it does |
|---|---|
| `transcribe FILE` | Text from a mono WAV file. `--engine` takes `parakeet`, `sense_voice` or `cohere_transcribe` |
| `clone --name NAME FILE` | Makes an English voice from a recording |
| `clone --name NAME --remove` | Deletes that voice and its recording |
| `models` | Lists the installed models |
| `listen` | Runs the listener |
| `live-try` | A short live conversation as a test. `--seconds`, `--provider`, `--headphones`, `--mic` |

## Options of listen

| Option | What it does |
|---|---|
| `--wake TEXT` | Wake phrase; can be given more than once |
| `--emergency TEXT` | Phrase that needs no wake phrase |
| `--resume TEXT` | Phrase that ends sleep |
| `--router URL` | Address of the voice bus |
| `--mic NAME` | Part of the microphone's name |
| `--engine NAME` | As for `transcribe` |
| `--partial LANGUAGE` | Live text: `en`, `de` or `""` for none |
| `--greeting TEXT` | Said after the wake phrase; `""` for silence |
| `--speaker NAME` | Name sent along with each command |
| `--no-replies` | Does not read answers aloud, except after an emergency phrase |
| `--config FILE` | Reads the settings from a JSON file |
| `--print-config` | Prints the settings in use and ends |

## Environment variables

| Variable | What it does |
|---|---|
| `GOOGLE_API_KEY`, `GEMINI_API_KEY` | Gemini key, when none is stored |
| `FISH_API_KEY` | Fish Audio key, when none is stored |
| `SPEECHCRAFT_MODELS` | Another folder for the models |
| `SPEECHCRAFT_DATA_DIR` | Another folder for settings, timeline and voiceprints |
| `SPEECHCRAFT_LIVE_MIC` | Microphone for live conversations |
| `SPEECHCRAFT_MIC_OPEN_TIMEOUT_S` | Seconds to wait for the microphone, 1 to 60 |

## The voice service

All addresses begin with `http://127.0.0.1:14132/api/v1`.

| Address | Method | What it does |
|---|---|---|
| `/speak` | POST | Speaks `text`; `voice`, `style` and `engine` are optional |
| `/tts` | POST | The same, but returns a WAV file |
| `/stop` | POST | Stops speaking |
| `/voices` | GET | Lists the voices |
| `/health` | GET | Reports what works and what is missing |
| `/live/start`, `/live/stop` | POST | Starts or ends a live conversation |
| `/live/status`, `/live/events` | GET | State and events of the conversation |
| `/live/update`, `/live/context`, `/live/video`, `/live/talk`, `/live/gate` | POST | Controls a running conversation |

## MCP tools

| Tool | What it does |
|---|---|
| `speechcraft_speak`, `speechcraft_stop_speaking`, `speechcraft_voices` | Speak, stop, list voices |
| `speechcraft_clone_voice` | Make or delete a voice from a recording |
| `speechcraft_transcribe`, `speechcraft_models` | Text from a WAV file, installed models |
| `speechcraft_timeline_manage` | List, add or remove narration paragraphs |
| `speechcraft_status`, `speechcraft_get_settings` | State and settings |
| `speechcraft_list_audio_devices`, `speechcraft_list_output_devices` | Microphones and speakers |
| `speechcraft_route_intent`, `speechcraft_probe_router` | Send a command to the voice bus, check the bus |
| `speechcraft_list_voiceprints`, `speechcraft_verify_voiceprint` | Enrolled voices, compare a voice. Not a lock |
| `speechcraft_synthesize`, `speechcraft_export_wav` | Test tones, not speech |
| `speechcraft_skill_read` | Instructions for the assistant |
| `speechcraft_llm_status`, `speechcraft_llm_list_models`, `speechcraft_llm_select`, `speechcraft_llm_set_key`, `speechcraft_llm_evict`, `speechcraft_llm_test` | The language model behind the chat dock |
