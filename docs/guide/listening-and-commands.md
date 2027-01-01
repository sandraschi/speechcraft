# Listening, transcription and commands

Everything on the **Local Listener** screen is recognised on your computer. No sound is sent to a cloud service.

![Local Listener with models, settings and file transcription](../screenshots/03_local_listener.png)

## Choose an engine

| Engine | Languages |
|---|---|
| Parakeet | German, English and other European languages |
| SenseVoice | Japanese, Chinese, Korean, English |
| Cohere | 14 languages; the app has no install button for it |

The top of the screen shows which models are installed. The install buttons there fetch the missing ones.

## Transcribe a file

Drop a mono WAV file onto the window, or type its path, and click **Transcribe File**. Then use **Copy** or **Export .txt**. Other formats, such as MP3, have to be converted to WAV first.

## Give spoken commands

The listener waits for a wake phrase, writes down the command that follows, and sends it to a "voice bus". The bus is a separate program that carries out commands. It is not part of SpeechCraft, and without it the listener still shows what it heard, but nothing happens with your command.

1. Pick the microphone. "Auto (skip loopback)" is a good start.
2. Check the wake phrase. It is `hey jarvis` until you change it.
3. Set "Fleet Bus URL" to the address of your voice bus.
4. Click **Start Local Listener**.
5. Say "hey jarvis", wait for the greeting, then say your command. A short pause ends it.

"Listener & Bus Events" at the bottom shows each step: the wake phrase, the text, and the answer. With **Speak replies** ticked, the answer is read aloud.

| Say | What happens |
|---|---|
| "hey jarvis" | The listener takes your next sentence as a command |
| "hey jarvis", then "go to sleep" | It ignores the wake phrase from now on |
| "wakey wakey" | It listens again |
| "stop all robots" | Is sent to the bus at once, without the wake phrase and even while asleep |

The emergency phrase only helps if the bus is running and knows it. It does not replace an emergency stop switch.

## See the text while you speak

"Live text" shows a command while you say it, in English or German. Click **Install (115 MB)** once, then choose the language. The text grows about every 1.3 seconds. The final text comes from the engine you chose above and can differ a little.

## Know who is speaking

SpeechCraft can put a name on a command when it knows the voice.

1. Open the **Audio Cockpit** and click **Start Mic**.
2. Open the **Voiceprint Vault**. If asked, click **Install the speaker model** (29 MB).
3. Type a name, speak for three seconds, then click **Enroll last 3 seconds**.
4. Speak again and click **Compare with last 3 seconds** to test it.
5. Start the Local Listener again. It reads the enrolled voices when it starts.

This is not a lock. A recording of the person matches too, so never use it to protect anything.

## Send a typed command

In the **Audio Cockpit**, under "Fleet voice bus", type a command and click **Send**. **Probe** tells you whether something answers at the address.

`set timer 5 minutes` works without a bus. It rings in SpeechCraft, but only while the window is open.
