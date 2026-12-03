# Gemini Live fixtures

Recorded from the real v1beta Live endpoint (model gemini-4-live) with
`scripts/record_live_fixtures.py`. The API key is not stored in them.

- `go_away.json` is hand-written from the API docs shape
  `{"goAway": {"timeLeft": "5s"}}`; the server sent none during the recording run.
- `audio_and_transcript.json` is the first audio message; if the server did not
  deliver audio and `outputTranscription` in one message, the recorder merges
  the first transcription into it so one fixture covers both.
