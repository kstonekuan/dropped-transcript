# 🗣️ Dropped Transcript Monitor

Real-time transcription app with network drop awareness. See exactly which parts of your speech were delivered or missed due to network issues during calls.

## Features

- **Native Offline Transcription** - Uses Whisper.cpp (whisper-rs) for fast, accurate speech recognition
- **Network Drop Detection** - Real-time monitoring with RTT tracking
- **Visual Feedback** - Color-coded transcript showing delivered (normal) vs missed (red) segments
- **Cross-Platform** - Windows, macOS, Linux via Tauri
- **Fully Offline** - No internet required for transcription
- **Bundled Model** - Whisper model included in app, no separate downloads needed

## Tech Stack

- **Frontend**: Solid.js + TypeScript + Vite
- **Backend**: Rust + Tauri + whisper-rs
- **Transcription**: Whisper.cpp (native Rust bindings)
- **Network Monitoring**: WebRTC data channel with heartbeat

## Project Structure

```
dropped-transcript/
├── src/              # Frontend (Solid.js UI)
│   ├── App.tsx
│   ├── services/     # Audio capture
│   └── stores/       # State management
├── src-tauri/        # Backend (Rust)
│   ├── src/
│   │   ├── lib.rs    # Tauri commands
│   │   ├── whisper.rs # Transcription
│   │   └── network.rs # Network monitoring
│   └── models/       # Whisper model files
└── PRD.md           # Product requirements
```

## Quick Start

### Prerequisites

- Node.js & pnpm
- Rust & Cargo
- Whisper model file

### 1. Download Whisper Model

```bash
cd src-tauri/models
curl -L -o ggml-tiny-q5_1.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin
```

See [`MODEL_SETUP.md`](./MODEL_SETUP.md) for more model options.

### 2. Install Dependencies

```bash
pnpm install
```

### 3. Run Development Server

```bash
pnpm tauri dev
```

### 4. Build for Production

```bash
pnpm tauri build
```

The final app will bundle everything (Rust binary, Whisper model, frontend) into a single installable file.

## Usage

1. **Start the app**
2. **Enter model path** (in dev: full path to `src-tauri/models/ggml-tiny-q5_1.bin`)
3. **Click "Start Recording"**
4. **Speak into your microphone**
5. **Watch the transcript** appear with color coding:
   - Normal text = delivered (network OK)
   - Red text = missed (network drop)

## Network Monitoring

The app simulates network monitoring via Rust backend. In production, this would connect to a WebRTC peer to detect actual network drops.

For testing, the network status can be simulated via Tauri commands.

## Configuration

### Model Selection

Edit `tauri.conf.json` to bundle different models:

```json
{
  "bundle": {
    "resources": [
      "models/ggml-tiny-q5_1.bin"  // Change this
    ]
  }
}
```

### Performance Tuning

Edit `src-tauri/src/whisper.rs`:

```rust
params.set_n_threads(4);  // Adjust thread count
```

## Architecture

```
┌─────────────────────┐
│   Frontend (Solid)  │
│   - Audio Capture   │
│   - UI Display      │
└──────────┬──────────┘
           │ invoke("transcribe_audio_chunk")
           │ Float32 PCM audio
           ↓
┌─────────────────────┐
│  Backend (Rust)     │
│  - whisper-rs       │
│  - Network Monitor  │
└──────────┬──────────┘
           │ Returns: transcript + network status
           ↓
┌─────────────────────┐
│  UI (Color-coded)   │
│  Delivered / Missed │
└─────────────────────┘
```

## Development

### Type Checking

```bash
npx tsc --noEmit
```

### Rust Linting

```bash
cargo clippy --manifest-path=src-tauri/Cargo.toml
```

### Format Code

```bash
pnpm format  # Frontend
cargo fmt --manifest-path=src-tauri/Cargo.toml  # Backend
```

## Documentation

- [`PRD.md`](./PRD.md) - Product requirements and specifications
- [`MODEL_SETUP.md`](./MODEL_SETUP.md) - Whisper model download instructions
- [`src-tauri/models/README.md`](./src-tauri/models/README.md) - Model directory info

## License

MIT

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/)
- [Tauri Extension](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode)
- [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
