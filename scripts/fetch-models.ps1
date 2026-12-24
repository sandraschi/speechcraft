<#
.SYNOPSIS
    Downloads SpeechCraft's local speech models (sherpa-onnx releases) once.

.DESCRIPTION
    Target folder: $env:SPEECHCRAFT_MODELS if set, else %LOCALAPPDATA%\speechcraft\models.
    About 900 MB in total. Models already present are skipped.

    - silero_vad.onnx                          voice activity detection
    - kws zipformer gigaspeech 3.3M            wake word / keyword spotting (English phrases)
    - SenseVoice int8 2024-07-17               Japanese, Chinese, Korean, Cantonese, English
    - Parakeet TDT 0.6B v3 int8                German, English and 23 other European languages

    Offline voices (text to speech, not fetched unless asked for, about 65 MB each):

    - voice-en  Piper en_US lessac medium       English, with lexicon-en-us.txt (6 MB)

    sherpa-onnx 2.x has no built-in phonemizer, so a voice needs a pronunciation lexicon.
    Upstream publishes an English one only; that is why there is no German voice here.

    More models, only when asked for:

    - speaker      WeSpeaker CAM++ (29 MB)              tells enrolled voices apart
    - stream-en    Kroko streaming zipformer, English   partial text while speaking
    - stream-de    Kroko streaming zipformer, German    partial text while speaking
    - voice-clone  Pocket TTS int8                      speaks in the voice of a recording

.PARAMETER Only
    Fetch just these: vad, kws, sensevoice, parakeet, voice-en,
    speaker, stream-en, stream-de, voice-clone.
    The default is the four speech-to-text and wake-word models; voices are extra:
    .\scripts\fetch-models.ps1 -Only voice-en
#>
param([string[]]$Only = @('vad', 'kws', 'sensevoice', 'parakeet'))

$ErrorActionPreference = 'Stop'
$root = if ($env:SPEECHCRAFT_MODELS) { $env:SPEECHCRAFT_MODELS } else { Join-Path $env:LOCALAPPDATA 'speechcraft\models' }
New-Item -ItemType Directory -Force -Path $root | Out-Null
$base = 'https://github.com/k2-fsa/sherpa-onnx/releases/download'

$models = @(
    @{ id = 'vad'; check = 'silero_vad.onnx'; url = "$base/asr-models/silero_vad.onnx"; archive = $false },
    @{ id = 'kws'; check = 'sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01\tokens.txt'; url = "$base/kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2"; archive = $true },
    @{ id = 'sensevoice'; check = 'sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17\tokens.txt'; url = "$base/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2"; archive = $true },
    @{ id = 'voice-en'; check = 'vits-piper-en_US-lessac-medium\tokens.txt'; url = "$base/tts-models/vits-piper-en_US-lessac-medium.tar.bz2"; archive = $true },
    @{ id = 'voice-en'; check = 'lexicon-en-us.txt'; url = "$base/tts-models/lexicon-en-us.txt"; archive = $false },
    @{ id = 'parakeet'; check = 'sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8\tokens.txt'; url = "$base/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2"; archive = $true },
    @{ id = 'speaker'; check = 'wespeaker_en_voxceleb_CAM++.onnx'; url = "$base/speaker-recongition-models/wespeaker_en_voxceleb_CAM++.onnx"; archive = $false },
    @{ id = 'stream-en'; check = 'sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06\tokens.txt'; url = "$base/asr-models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2"; archive = $true },
    @{ id = 'stream-de'; check = 'sherpa-onnx-streaming-zipformer-de-kroko-2025-08-06\tokens.txt'; url = "$base/asr-models/sherpa-onnx-streaming-zipformer-de-kroko-2025-08-06.tar.bz2"; archive = $true },
    @{ id = 'voice-clone'; check = 'sherpa-onnx-pocket-tts-int8-2026-01-26\vocab.json'; url = "$base/tts-models/sherpa-onnx-pocket-tts-int8-2026-01-26.tar.bz2"; archive = $true }
)

foreach ($m in $models | Where-Object { $Only -contains $_.id }) {
    if (Test-Path (Join-Path $root $m.check)) {
        Write-Host "[skip] $($m.id) ($($m.check)) already present"
        continue
    }
    $file = Join-Path $root ([IO.Path]::GetFileName($m.url))
    Write-Host "[get ] $($m.id) <- $($m.url)"
    Invoke-WebRequest -UseBasicParsing -Uri $m.url -OutFile $file -TimeoutSec 3600
    if ($m.archive) {
        Write-Host "[untar] $file"
        # Windows' own tar (bsdtar). A GNU tar earlier on PATH (Git Bash) reads "C:" as a host name.
        $tarExe = Join-Path $env:SystemRoot 'System32\tar.exe'
        if (-not (Test-Path $tarExe)) { $tarExe = 'tar' }
        & $tarExe -xjf $file -C $root
        if ($LASTEXITCODE -ne 0) { throw "tar failed for $file" }
        Remove-Item $file
    }
    if (-not (Test-Path (Join-Path $root $m.check))) { throw "$($m.id): $($m.check) missing after download" }
    Write-Host "[ ok ] $($m.id)"
}
Write-Host "Models in $root"
