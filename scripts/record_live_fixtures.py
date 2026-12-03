r"""One-off recorder for Gemini Live server messages (test fixtures).

Run with speech-mcp's venv (it has `websockets`):
  D:\Dev\repos\speech-mcp\.venv\Scripts\python.exe scripts\record_live_fixtures.py

The API key is read from speech-mcp's .env (GOOGLE_API_KEY) and is never
printed or written. Fixtures land in crates/speechcraft-core/tests/fixtures/live/.
"""
import asyncio
import json
import pathlib
import sys

import websockets

MODEL = "gemini-4-live"
ENV = pathlib.Path(r"D:\Dev\repos\speech-mcp\.env")
OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/speechcraft-core/tests/fixtures/live"
URL = (
    "wss://generativelanguage.googleapis.com/ws/"
    "google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key="
)
WANTED = [
    "setup_complete",
    "audio_and_transcript",
    "tool_call",
    "interrupted",
    "turn_complete",
    "resumption_update",
    "go_away",
]


def read_key():
    for line in ENV.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line.startswith("GOOGLE_API_KEY="):
            return line.split("=", 1)[1].strip().strip('"').strip("'")
    sys.exit("GOOGLE_API_KEY not found in speech-mcp .env")


def kinds(msg):
    found = set()
    sc = msg.get("serverContent") or {}
    if "setupComplete" in msg:
        found.add("setup_complete")
    parts = (sc.get("modelTurn") or {}).get("parts") or []
    if any("inlineData" in p for p in parts):
        found.add("audio")
    if "outputTranscription" in sc:
        found.add("transcript")
    if "toolCall" in msg:
        found.add("tool_call")
    if sc.get("interrupted"):
        found.add("interrupted")
    if sc.get("turnComplete"):
        found.add("turn_complete")
    if "sessionResumptionUpdate" in msg:
        found.add("resumption_update")
    if "goAway" in msg:
        found.add("go_away")
    return found


def decode(raw):
    if isinstance(raw, bytes):
        raw = raw.decode("utf-8")
    return json.loads(raw)


async def main():
    key = read_key()
    setup = {
        "setup": {
            "model": "models/" + MODEL,
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": {"voiceConfig": {"prebuiltVoiceConfig": {"voiceName": "Algenib"}}},
            },
            "systemInstruction": {"parts": [{"text": "Du bist ein hilfreicher Orgelassistent. Antworte kurz auf Deutsch."}]},
            "tools": [{
                "functionDeclarations": [{
                    "name": "organ_console",
                    "description": "Zeigt die aktuell geladene Orgel.",
                    "parameters": {"type": "object", "properties": {}},
                }]
            }],
            "inputAudioTranscription": {},
            "outputAudioTranscription": {},
            "sessionResumption": {},
        }
    }
    saved = {}
    first_audio = None
    first_transcript = None

    def save(name, msg):
        if name not in saved:
            saved[name] = msg

    async with websockets.connect(URL + key, max_size=None) as ws:
        await ws.send(json.dumps(setup))
        sent_text = False
        answered = False
        turns_done = 0
        try:
            async with asyncio.timeout(60):
                while True:
                    msg = decode(await ws.recv())
                    ks = kinds(msg)
                    for k in ks:
                        if k == "audio" and first_audio is None:
                            first_audio = msg
                        if k == "transcript" and first_transcript is None:
                            first_transcript = msg
                        if k in WANTED:
                            save(k, msg)
                    if "setup_complete" in ks and not sent_text:
                        sent_text = True
                        await ws.send(json.dumps({"realtimeInput": {"text": "Was ist geladen? Benutze das Werkzeug."}}))
                    if "tool_call" in ks and not answered:
                        answered = True
                        calls = msg["toolCall"]["functionCalls"]
                        await ws.send(json.dumps({"toolResponse": {"functionResponses": [
                            {"id": c["id"], "name": c["name"], "response": {"organ": "Pitea"}} for c in calls
                        ]}}))
                    if "turn_complete" in ks and answered:
                        turns_done += 1
                        if turns_done == 1:
                            # provoke an interruption: ask for a long answer, then talk over it
                            await ws.send(json.dumps({"realtimeInput": {"text": "Erzaehle mir ausfuehrlich ueber Orgelbau."}}))
                            await asyncio.sleep(1.5)
                            await ws.send(json.dumps({"clientContent": {"turns": [{"role": "user", "parts": [{"text": "Stopp, kurz bitte."}]}], "turnComplete": True}}))
                        elif turns_done >= 3:
                            break
                    if all(w in saved for w in WANTED if w not in ("go_away", "audio_and_transcript")) and first_audio and first_transcript:
                        break
        except (TimeoutError, websockets.ConnectionClosed):
            pass

    if "audio_and_transcript" not in saved and first_audio is not None:
        combined = json.loads(json.dumps(first_audio))
        if first_transcript is not None:
            combined["serverContent"]["outputTranscription"] = first_transcript["serverContent"]["outputTranscription"]
        saved["audio_and_transcript"] = combined

    OUT.mkdir(parents=True, exist_ok=True)
    for name in WANTED:
        if name in saved:
            (OUT / (name + ".json")).write_bytes((json.dumps(saved[name], indent=2) + "\n").encode("utf-8"))
            print("wrote", name)
        else:
            print("MISSING", name)


asyncio.run(main())
