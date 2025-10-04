# Whisper Model Setup

## Download the Model

You need to download a Whisper GGML model file and place it in the `src-tauri/models/` directory.

### Recommended Model: ggml-tiny-q5_1.bin

Download from the official Whisper.cpp repository:

```bash
# Create models directory
mkdir -p src-tauri/models

# Download the tiny quantized model (~75MB)
curl -L -o src-tauri/models/ggml-tiny-q5_1.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin
```

### Alternative Models

You can use different models depending on your accuracy vs performance needs:

| Model | Size | Speed | Accuracy |
|-------|------|-------|----------|
| `ggml-tiny-q5_1.bin` | ~75MB | Fastest | Good |
| `ggml-base-q5_1.bin` | ~150MB | Fast | Better |
| `ggml-small-q5_1.bin` | ~500MB | Medium | Best |

Download from: https://huggingface.co/ggerganov/whisper.cpp/tree/main

## Bundle the Model

The model will be automatically bundled with your Tauri app if you add it to `tauri.conf.json`:

```json
{
  "tauri": {
    "bundle": {
      "resources": ["src-tauri/models/ggml-tiny-q5_1.bin"]
    }
  }
}
```

## Using the Model

When running the app, provide the path to the model:

- **Development**: Use the full path to `src-tauri/models/ggml-tiny-q5_1.bin`
- **Production**: The model will be bundled and accessible via Tauri's resource resolver

## Testing Locally

Before bundling, test with the development path:

1. Download the model as shown above
2. Run `pnpm tauri dev`
3. Enter the path: `/path/to/dropped-transcript/src-tauri/models/ggml-tiny-q5_1.bin`
4. Start recording and test transcription

## Production Build

```bash
# Build the app with bundled model
pnpm tauri build
```

The final app will include:
- Native Rust transcription engine
- Whisper model file
- All frontend assets

Users won't need to download anything separately!
