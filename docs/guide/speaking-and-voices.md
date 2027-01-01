# Speaking text and voices

## Choose what speaks

Open **Settings** and look at "Speech engines in use". Next to "Speaking text", choose **Gemini (cloud, needs a key)** or **Offline voice (this computer)**. The line "Used right now" shows what will really speak. If you have no Gemini key but an offline voice is installed, SpeechCraft uses the offline voice.

This choice holds for the Dashboard, the Prosody Sculptor, the Spoken Timeline and spoken replies.

## Speak a sentence

On the **Dashboard**, type into "Quick Speak" and click **Speak Now**. With Gemini you can also set:

- **Voice**: 30 voices, each with a short note on its character.
- **Style**: how it should sound, in your own words, for example `warm, clear, calm`. The style is not read aloud.

The offline voice ignores the style.

## Build a style with sliders

The **Prosody Sculptor** turns five sliders into a style line for Gemini: pitch, pace, warmth, breathiness and gravity. Start from a preset such as "Audiobook Narrator", move the sliders and watch the "Style line" change.

1. Type a sentence under "Sentence to try".
2. Click **Speak**.
3. Click **Use in Timeline** to use the same style for your narration, or **Copy** to paste it somewhere else.

The sliders describe a delivery to Gemini. They do not set an exact pitch or speed, so two attempts can sound a little different. **Play test tone** plays a tone shaped by the sliders, not a voice.

## Make a voice from a recording

SpeechCraft can make an English offline voice from a short recording. Use your own voice, or the voice of someone who has agreed to it.

![Voiceprint Vault with the "Speak in a recorded voice" card](../screenshots/02_voiceprint_vault.png)

1. Record 3 to 30 seconds of clear English speech, without music or other voices, and save it as a mono WAV file. Keep the original quality, 24 kHz or more.
2. Open the **Voiceprint Vault** and find "Speak in a recorded voice". If asked, click **Install the cloning model** (98 MB).
3. Type a name, then drop the file onto the window or type its path.
4. Click **Make voice**. SpeechCraft makes the voice, tries it, and tells you how much it sounds like the recording.
5. Choose the new voice under **Settings > Speaking text**.

| Likeness | What it means |
|---|---|
| 0.45 or more | It sounds like the recording |
| 0.30 to 0.44 | It sounds a little like it |
| Under 0.30 | It does not. Try a clearer recording |

The voice speaks English only. A test with a French speaker gave a voice that did not sound like the person. **Delete** next to a voice removes it together with its recording.
