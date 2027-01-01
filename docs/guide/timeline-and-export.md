# Narration: timeline and WAV export

The **Spoken Timeline** is for longer texts such as a narration, a lesson or a video voiceover. You write paragraphs, listen to each one, and export them together as one WAV file.

## Write and listen

1. Choose the speech engine at the top, not "Test tone".
2. With Gemini, choose a "Voice for new paragraphs".
3. Type or paste a paragraph and click **Add paragraph**.
4. Click **Play** on the paragraph to hear it.

With Gemini, each paragraph keeps the voice that was chosen when you added it, so two voices can take turns. The offline engine reads every paragraph in the one offline voice chosen in **Settings**.

**Edit** changes the text, **Up** and **Down** change the order, and **Delete** removes the paragraph.

The timeline is saved by itself. It is still there at the next start.

## Set the style

"Style" holds one description for the whole timeline, for example `warm, slow, dramatic`. You can type it, or build it in the **Prosody Sculptor** and click **Use in Timeline**. It works with Gemini only.

## Export

Click **Export WAV (-16 LUFS)**. Every paragraph is spoken again, with a short pause between them, and joined into one file in `Documents\SpeechCraft`. **Open export folder** takes you there.

With Gemini, each export sends every paragraph to Google again. This counts against your key's limits.

If one paragraph fails, the export stops, names the paragraph, and writes no file.

## About loudness

The export is set to -16 LUFS, a common level for podcasts, and its true peak stays under -1 dBTP. The status bar shows the measured values. If a loud peak stands in the way, the whole file becomes a little quieter instead; the status bar says so.

## What it does not do

The export is a WAV file only, not MP3 or FLAC. You cannot import sound, trim it or add music. Use an audio editor for that.

**Test tone** plays tones as long as the text. It lets you check levels without a voice.
