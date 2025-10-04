# Whisper Model Files

Place your Whisper GGML model file here.

## Quick Setup

```bash
# Download the tiny quantized model (~75MB) - recommended for testing
curl -L -o ggml-tiny-q5_1.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin
```

## Model Options

- **ggml-tiny-q5_1.bin** (~75MB) - Fast, good accuracy
- **ggml-base-q5_1.bin** (~150MB) - Better accuracy
- **ggml-small-q5_1.bin** (~500MB) - Best accuracy

Download from: https://huggingface.co/ggerganov/whisper.cpp/tree/main

## Important

The model file specified in `tauri.conf.json` (`ggml-tiny-q5_1.bin`) will be bundled with the application when you run `pnpm tauri build`.
