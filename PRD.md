# PRD: Real-Time Transcription with Network Drop Awareness

---

## 1. Product Vision

Enable users on real-time video/audio calls to **see exactly what parts of their speech were delivered or missed** due to network issues. This improves situational awareness, ensures accountability, and reduces miscommunication in remote meetings.

---

## 2. Target Users

- Remote workers in meetings (Zoom, Google Meet, Teams)
- Podcasters or content creators recording live
- Developers or QA teams testing voice-based apps

---

## 3. Goals & Success Metrics

**Goals:**

1. Provide **live transcription** of user audio.
2. Detect **network drops** or packet loss during transmission.
3. Show **delivered vs missed transcript segments** in real time.
4. Minimize infrastructure requirements (offline transcription, STUN for NAT traversal).

**Success Metrics:**

- 95%+ accuracy of local transcription (Vosk small model).
- Heartbeats correctly detect network drops within ~500ms RTT.
- Delivered/missed transcript UI updates in <1s latency.
- Cross-platform support (Windows, Mac, Linux via Tauri).

---

## 4. User Stories

| ID  | Story                                                                                      | Acceptance Criteria                                                             |
| --- | ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| US1 | As a user, I want to see a live transcript of my speech                                    | Transcript updates in real time while speaking                                  |
| US2 | As a user, I want to see which parts of my speech failed to transmit due to network issues | Missed transcript segments appear in a distinct color or section                |
| US3 | As a developer, I want offline transcription                                               | Works without internet connectivity (Vosk small model)                          |
| US4 | As a user, I want minimal setup                                                            | Only requires Tauri app; no full signaling server needed for single remote peer |
| US5 | As a user, I want real network drop detection                                              | Heartbeats over WebRTC + STUN accurately reflect packet loss                    |

---

## 5. Features

1. **Live Audio Capture**
   - Capture microphone audio in chunks (1–2s).
   - Convert to PCM16 for backend processing.

2. **Offline Transcription**
   - Use whisper-rs (native Rust bindings) for Whisper model.
   - Process audio chunks in Rust backend with native performance.
   - Return partial transcripts for incremental display.
   - Model file (ggml-tiny-q5_1.bin ~75MB) bundled with application.

3. **Network Monitoring**
   - Hidden WebRTC data channel to a remote peer.
   - Use STUN for NAT traversal.
   - Heartbeat messages measure RTT.
   - `connectionOk` boolean to determine delivered/missed status.

4. **Delivered/Missed Transcript UI**
   - Delivered: normal color.
   - Missed: highlighted in red or separate panel.
   - Updates in real time.

5. **Minimal Signaling for Single Peer**
   - Direct SDP exchange via HTTP or local IPC.
   - No full signaling server needed for one controlled remote peer.
   - Optional server-based signaling for multi-peer setup.

---

## 6. Architecture Diagram

```text
+---------------------------+       +------------------+       +----------------+
| Tauri Frontend (Solid.js) |       | Rust Backend     |       | Remote Peer    |
|                           | <---> | (whisper-rs +    | <---> | (WebRTC Data)  |
|                           |       |  WebRTC Monitor) |       +----------------+
| - Audio Capture           |       +------------------+              ^
| - Transcript UI           |              ^                          |
+---------------------------+              |                    STUN Server
       |                            Network Status            (NAT Traversal)
       | invoke("transcribe_audio") Heartbeat/RTT
       | PCM Float32 chunks
       v
   Rust Backend
       |
       | whisper-rs (native)
       | + connectionOk status
       v
  Delivered / Missed Transcript UI

STUN server used for ICE negotiation.
Rust backend handles transcription AND network monitoring.
Frontend sends audio chunks via Tauri invoke.
Rust returns transcript text + connectionOk status.

Legend:
- Solid arrows: data flow
- Dashed arrows: control/heartbeat messages
````

---

## 7. Technical Stack

| Component          | Choice                                       | Reason                                      |
| ------------------ | -------------------------------------------- | ------------------------------------------- |
| Frontend           | Tauri + Solid.js                             | Cross-platform, reactive UI                 |
| Backend            | Rust (whisper-rs + WebRTC monitoring)        | Native performance, efficient               |
| Transcription      | whisper-rs (ggml-tiny model bundled)         | Native speed, offline, bundled in binary    |
| Network monitoring | WebRTC data channel (Rust backend)           | Low-latency, reliable, works behind NAT     |
| NAT traversal      | Public STUN server                           | Minimal infrastructure, free                |
| Signaling          | Direct SDP exchange / optional HTTP endpoint | Avoid full signaling server for single peer |

---

## 8. Non-functional Requirements

* Offline operation for transcription.
* Low-latency UI (<1s update).
* Cross-platform: Windows, Mac, Linux.
* Minimal external dependencies.

---

## 9. Acceptance Criteria

1. **Transcription Accuracy**

   * Whisper.wasm transcribes audio chunks reliably (tiny model: 2-3x real-time performance).
   * Transcription runs entirely in browser without backend calls.
2. **Network Monitoring**

   * Heartbeats detect connection loss within ~500ms.
3. **UI**

   * Delivered/missed transcript updates in real time.
4. **Deployment**

   * Can run entirely locally.
   * Whisper.wasm and model files bundled with Tauri app.
   * Optionally connects to one remote peer over public STUN.
5. **Platform Support**

   * Works identically on Windows, Mac, and Linux.
   * No platform-specific compilation needed for transcription.

---

## 10. Future Enhancements

* Multi-user support with hosted signaling server.
* TURN server fallback for strict NATs.
* Persistent transcript storage (SQLite or JSON).
* Visual timeline of delivered vs missed segments.
* Integration with popular meeting platforms (Zoom, Meet, Teams).

---

## 11. Implementation Notes

* **PCM Chunks**: audio captured every 1–2s → converted to Float32 PCM → sent to whisper.wasm in frontend.
* **WASM Bundling**: whisper.wasm + model files (tiny.bin ~75MB) bundled in Tauri app's public/assets folder.
* **Heartbeat Mechanism**: hidden WebRTC data channel → sends timestamps → computes RTT → updates `connectionOk`.
* **Delivered vs Missed Logic**: if `connectionOk` is true when chunk processed → mark as delivered; else → mark as missed.
* **STUN-only NAT traversal**: sufficient for a single controlled remote peer; TURN optional for stricter NATs.
* **Platform Agnostic**: No Rust compilation needed for transcription, works identically on Windows/Mac/Linux.

---

## 12. Optional Visual Pipeline

```text
Microphone → PCM Chunks → Tauri Frontend
        │
        │ whisper.wasm (in-browser)
        v
   Transcription Results
        │
        │ Query connectionOk status
        │ invoke("get_network_status")
        v
   Rust Backend (WebRTC Monitor)
        │
        │ Returns connectionOk + RTT
        v
 Delivered / Missed Transcript UI
        ^
        │
  WebRTC Heartbeats (Rust)
        │
  Remote Peer (STUN-assisted)
```

* Transcription happens in frontend (whisper.wasm)
* Network monitoring happens in Rust backend (WebRTC)
* Frontend queries Rust for network status when processing transcripts
* Rust manages heartbeat and connectionOk state
* Highlights delivered vs missed transcript segments in real time
