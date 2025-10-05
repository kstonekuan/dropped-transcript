# 🗣️ Dropped Transcript Monitor

Real-time transcription app with network drop awareness. See exactly which parts of your speech were delivered or missed due to network issues during calls.

## Features

- **Native Offline Transcription** - Uses Whisper.cpp (whisper-rs) for fast, accurate speech recognition
- **Dual Network Monitoring Modes**:
  - **Simulated Mode** - For testing without a peer connection
  - **Real WebRTC Mode** - P2P connection with heartbeat monitoring (100ms intervals)
- **Real-time RTT Tracking** - Monitor network latency with sub-second precision
- **Visual Feedback** - Color-coded transcript showing delivered (normal) vs missed (red) segments
- **Cross-Platform** - Windows, macOS, Linux via Tauri
- **Fully Offline** - No internet required for transcription
- **STUN-based NAT Traversal** - Connects peers behind firewalls

## Tech Stack

- **Frontend**: Solid.js + TypeScript + Vite
- **Backend**: Rust + Tauri + whisper-rs
- **Transcription**: Whisper.cpp (native Rust bindings)
- **Network Monitoring**: WebRTC data channel with heartbeat

## Project Structure

```
dropped-transcript/
├── src/              # Frontend (Solid.js UI)
│   ├── App.tsx       # Main UI with mode toggle & WebRTC setup
│   ├── App.css       # Styling
│   ├── services/     # Audio capture
│   └── stores/       # State management
├── src-tauri/        # Backend (Rust)
│   ├── src/
│   │   ├── lib.rs         # Tauri commands
│   │   ├── whisper.rs     # Transcription engine
│   │   ├── network.rs     # Network monitor (dual mode)
│   │   └── webrtc_peer.rs # WebRTC P2P connection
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

### Basic Setup

1. **Start the app**
2. **Choose Network Monitoring Mode**:
   - **Simulated** - For quick testing without peer setup
   - **Real** - For actual WebRTC connection monitoring
3. **Enter model path** (in dev: full path to `src-tauri/models/ggml-tiny-q5_1.bin`)
4. **Click "Start Recording"**
5. **Speak into your microphone**
6. **Watch the transcript** appear with color coding:
   - Normal text = delivered (network OK)
   - Red text = missed (network drop)

### WebRTC Connection Setup (Real Mode)

To test real network monitoring with another instance:

#### Option 1: You Initiate Connection

1. Select **Real WebRTC Connection** mode
2. Click **"Create Offer"**
3. Copy the SDP offer (JSON text)
4. Send it to your peer (via email, chat, etc.)
5. Receive their SDP answer
6. Paste the answer in the "Paste Peer's Answer" field
7. Click **"Connect"**

#### Option 2: Peer Initiates Connection

1. Select **Real WebRTC Connection** mode
2. Receive SDP offer from your peer
3. Paste it in the "Paste Peer's Offer" field
4. Click **"Create Answer"**
5. Copy your SDP answer
6. Send it back to your peer

Once connected, heartbeats will be exchanged every 100ms and RTT will be displayed.

### Simulated Mode (For Testing)

No peer setup required. The network status will be simulated - you can use the browser console to call:
```javascript
await invoke("mark_network_connected", { rtt: 50 });
await invoke("mark_network_disconnected");
```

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
┌─────────────────────────┐
│   Frontend (Solid.js)   │
│   - Audio Capture       │
│   - UI Display          │
│   - Mode Toggle         │
└──────────┬──────────────┘
           │ Tauri Commands
           │ - transcribe_audio_chunk
           │ - set_network_mode
           │ - create_webrtc_offer/answer
           ↓
┌─────────────────────────┐      ┌──────────────────┐
│   Backend (Rust)        │◄────►│  Remote Peer     │
│   - whisper-rs          │      │  (WebRTC)        │
│   - NetworkMonitor      │      └──────────────────┘
│     • Simulated mode    │             ▲
│     • Real WebRTC mode  │             │
│   - WebRTCPeer          │      STUN Server
│     • Data channel      │      (NAT Traversal)
│     • Heartbeat (100ms) │
│     • RTT calculation   │
└──────────┬──────────────┘
           │ Returns: transcript + network status
           ↓
┌─────────────────────────┐
│  UI (Color-coded)       │
│  - Delivered (normal)   │
│  - Missed (red)         │
│  - RTT display          │
└─────────────────────────┘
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
