# The workspace

## The ten screens

You reach every screen from the button bar at the top, the sidebar on the left, the **Studio** menu, or the command palette.

| Screen | What you do there |
|---|---|
| Dashboard | Check that all is ready, speak a quick sentence, jump to the other screens |
| Gemini 4 Live | Hold a spoken conversation, or use a live interpreter |
| Local Listener | Wake word, spoken commands, transcription of files |
| Audio Cockpit | Test the microphone and speakers, send typed commands |
| Prosody Sculptor | Build a delivery style with sliders and try it |
| Spoken Timeline | Write narration and export it as one WAV file |
| Voiceprint Vault | Enroll voices, and make a voice from a recording |
| LLM & AI | Choose the language model behind the chat dock |
| Settings | Devices, speech engine, keys, language, skins |
| Help | Help pages and documents, readable without a network |

## The bars around it

| Part | Shortcut |
|---|---|
| Button bar | Ctrl+B |
| Left sidebar | Ctrl+Shift+B |
| Chat dock on the right | Ctrl+J |
| Status bar at the bottom | **View > Show Status Bar** |

**Window > Reset Panel Layout** shows all four again. The status bar shows the last message, so look there after a click. It also shows whether the listener is running.

## The command palette

Press **Ctrl+K**, type a few letters of a screen, skin or help topic, and press Enter. The arrow keys move through the list, Esc closes it.

## Skins, zoom and language

- **View > Interface Skin** lists the eleven skins. **Settings** also has card styles and moving backgrounds.
- Hold Ctrl and turn the mouse wheel to zoom, from 75% to 225%. **View > Reset Zoom (100%)** goes back.
- The language box at the top right offers English, German, French, Spanish, Japanese, Korean and Chinese. Menus and main headings are translated; most text inside the screens is English.

**File > Save Settings** keeps your settings for the next start.

## Checking the microphone and speakers

In the **Audio Cockpit**, pick your microphone and click **Start Mic**. The display shows the sound as a spectrum, a waveform or a level. It stays flat while the microphone is off. Under "Speakers", pick a device and click **Play test tone**.

The speaker you pick is used for everything SpeechCraft plays. If it is unplugged later, the Windows default takes over.

## The chat dock

The dock on the right is a written chat with a language model. Choose the provider and model under **LLM & AI**: Ollama and LM Studio run on your computer, the others are cloud services and need their own key. Before the first message to a cloud service, SpeechCraft asks for your agreement, because it also sends details about the studio, such as the open screen.

Ctrl+Enter sends the message. **Speak** reads one answer aloud, **Auto-Speak** reads all of them.

## Your files

| What | Where |
|---|---|
| Settings, timeline, enrolled voices | `%LOCALAPPDATA%\speechcraft` |
| Speech models | `%LOCALAPPDATA%\speechcraft\models` |
| Chat history | `%LOCALAPPDATA%\speechcraft\chat` |
| Exported WAV files | `Documents\SpeechCraft` |

**Settings > Open data folder** opens the first one.
