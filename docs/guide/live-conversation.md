# Live conversation

On the **Gemini 4 Live** screen you talk with a model and it answers aloud. This needs a Gemini key and the internet. Your voice, and any picture you send, goes to Google.

## Start talking

1. Choose a voice and a microphone.
2. Choose the audio mode:
   - **Speaker (gated)**: the microphone is held back while the model speaks, so it does not hear itself. Use this without headphones.
   - **Headphones (full duplex)**: the microphone stays open, and you can interrupt at any time.
3. Click **Start Gemini 4 Live** and speak.

The state line says whether SpeechCraft is connecting, listening, or the model is speaking. The transcript shows both sides. **Stop Live Session** ends it.

In speaker mode, hold **Hold to Talk (Barge-In)** to interrupt the model.

## Settings for a session

- **System Instruction**: tell the model who it is and how it should answer.
- **Thinking Level**: leave it on Default for quick answers. Medium or High is for harder questions and takes longer.

## Use it as an interpreter

Choose the "Gemini 4 Live Translate" model and set "Target Language". Speak, and the answer comes back in the target language.

## Type instead of speaking

The "Send" line has two modes. **Realtime** sends a message that the model answers. **Context (silent)** gives it information without interrupting the conversation.

## Show it something

- **Send Screen Snapshot** sends one picture of your main screen.
- **Auto Screen (3s)** sends one every three seconds until you untick it.
- **Send File** sends a JPG file.

The whole main screen is sent. Close anything private first, above all before you use Auto Screen.

## Fish Audio instead of Gemini

Under "Provider" you can choose Fish Audio Realtime1-Mini. It needs a Fish Audio key, stored in **Settings**, and does voice only: no pictures, no translation, no thinking level. This provider has not been tested against the real Fish Audio service yet.
