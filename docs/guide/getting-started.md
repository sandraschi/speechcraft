# Getting started

About ten minutes, plus the time for the downloads. At the end you have heard a sentence and turned a recording into text.

## Install

1. Open the [latest release](https://github.com/sandraschi/speechcraft/releases/latest) and download the file whose name ends in `-setup.exe`.
2. Run it. It installs for your user only and needs no administrator rights. The program is not signed, so Windows SmartScreen may ask: choose "More info", then "Run anyway".
3. Start SpeechCraft from the Start Menu.

`SHA256SUMS.txt` on the same page lists the checksums, in case you want to compare the download.

## The welcome screen

The first start shows a welcome screen with three cards: "Speak a sentence", "Talk live" and "Listen offline". Below them, three marks show whether a microphone, a voice and the local models are there. Click a card to go to that screen, or "Enter the studio" for the Dashboard.

Untick "Show this welcome screen on startup" if you do not want to see it again. **Help > Welcome Screen...** brings it back.

## Give it a voice

SpeechCraft needs one of these two to speak:

| | Offline voice | Gemini voices |
|---|---|---|
| Languages | English only | Many, with 30 voices |
| Needs | One download, 71 MB | A Google Gemini key and the internet |
| Your text | Stays on your computer | Is sent to Google |
| Delivery style ("calm", "dramatic") | No | Yes |

**Offline voice:** open **Settings**, find "Speech engines in use" and click **Install English (71 MB)**.

**Gemini:** get a key at [aistudio.google.com/apikey](https://aistudio.google.com/apikey), paste it under **Settings > API keys** and click **Store**. The key is kept in the Windows Credential Manager, not in a file.

You can have both and switch between them under "Speaking text" in Settings.

## Hear your first sentence

1. Open the **Dashboard**.
2. In the "Quick Speak" card, type a sentence.
3. Click **Speak Now**. **Stop** ends it.

No sound? See [Troubleshooting and FAQ](troubleshooting-and-faq.md).

## Turn a recording into text

1. Open the **Local Listener**. If the models are missing, click **Install DE/EN Models (~680 MB)**. This covers German, English and other European languages. **Install All Models (~900 MB)** adds Japanese, Chinese and Korean.
2. Wait until "Silero VAD" and "Parakeet v3" are marked OK.
3. Drag a mono WAV file onto the window, or type its path under "Offline Audio File Transcription (.wav)".
4. Click **Transcribe File**. **Copy** puts the text on the clipboard; **Export .txt** saves it next to the recording.

The models are downloaded once. After that, transcription needs no network.

## Where to go next

- Learn your way around: [The workspace](workspace.md)
- Speak with a certain voice or style: [Speaking text and voices](speaking-and-voices.md)
- Say "hey jarvis" and give a command: [Listening, transcription and commands](listening-and-commands.md)
- Record a narration: [Narration: timeline and WAV export](timeline-and-export.md)
