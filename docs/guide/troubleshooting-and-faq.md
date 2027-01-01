# Troubleshooting and FAQ

## The microphone does not work

1. Open Windows **Settings > Privacy & security > Microphone**. Turn on "Microphone access", "Let apps access your microphone" and "Let desktop apps access your microphone".
2. Close other programs that use the microphone, such as a video call.
3. In the **Audio Cockpit**, click **Refresh**, pick the microphone and click **Start Mic**. The display should move when you speak.

SpeechCraft gives up after 15 seconds when Windows does not open the microphone. This can happen the first time after the computer starts. Wait two minutes and try again.

The app and `speechcraft-mcp.exe` are two programs to Windows. Allowing one does not allow the other.

## Find out what is missing

Run `speechcraft-mcp.exe --health` as shown in [Working headless](working-headless.md). It lists what is missing. You can report a problem at [github.com/sandraschi/speechcraft/issues](https://github.com/sandraschi/speechcraft/issues); add the version number from **Help > About SpeechCraft**.

## Common problems

| What you see | What to do |
|---|---|
| "Nothing can speak yet" | Store a Gemini key or install the offline voice, both in **Settings** |
| No sound, but no error | Pick the right device under **Settings > Speakers** and play the test tone in the **Audio Cockpit** |
| Text is read in the wrong accent | The offline voice speaks English only. Use Gemini for other languages |
| The wake phrase is not noticed | Check that the listener is running and uses the right microphone. Speak the phrase clearly, then pause |
| Commands are heard, but nothing happens | The voice bus is not reachable. Click **Probe** in the **Audio Cockpit** |
| "MISSING" next to a model | Click an install button on the **Local Listener** screen |
| The model talks to itself in a live session | Choose **Speaker (gated)**, or use headphones |
| A new key in an environment variable has no effect | A key stored in **Settings** always wins. Store the new one there |
| The window is too large or too small | **View > Reset Zoom (100%)** |

## Questions

**What leaves my computer?** Text you speak with Gemini, live conversations, and chat messages to a cloud model. The offline voice, the wake word, transcription, voiceprints and voices made from recordings stay on your computer. A spoken command goes to the voice bus address you set.

**Does it cost anything?** SpeechCraft is free. Google and other cloud services have their own limits and prices for your key.

**Can I use it without the internet?** Yes, after the downloads: transcription, the wake word and the English offline voice. Live conversation always needs the internet.

**Is there an offline voice in German?** No, English only so far.

**Can I record in the app?** No. Voices and transcriptions start from a WAV file you recorded elsewhere.

**Can voiceprints protect something?** No. A recording of the person is accepted too.

**Can I transcribe an MP3?** Convert it to a mono WAV file first.

**How do I delete everything?** Remove your keys with **Clear** in **Settings**, uninstall SpeechCraft in Windows, then delete the folder `%LOCALAPPDATA%\speechcraft`. Your exports in `Documents\SpeechCraft` stay until you delete them.
