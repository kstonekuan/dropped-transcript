import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import "./App.css";
import { AudioCaptureService } from "./services/audioCapture";
import {
	clearTranscript,
	initializeWhisper,
	processAudioChunk,
	setNetworkMode,
	setRecordingStatus,
	updateNetworkStatus,
	useTranscriptStore,
} from "./stores/transcriptStore";

type NetworkMode = "simulated" | "real";

function App() {
	const [transcriptStore] = useTranscriptStore();
	const [audioService] = createSignal(new AudioCaptureService());
	const [isInitialized, setIsInitialized] = createSignal(false);
	const [errorMessage, setErrorMessage] = createSignal("");
	const [modelPath, setModelPath] = createSignal("");
	const [networkMode, setNetworkModeSignal] =
		createSignal<NetworkMode>("simulated");
	const [isSimulatedConnected, setIsSimulatedConnected] = createSignal(false);
	const [peerServerUrl] = createSignal(
		import.meta.env.VITE_PEER_SERVER_URL || "http://localhost:8080",
	);
	let websocket: WebSocket | null = null;

	function connectWebSocket() {
		if (websocket?.readyState === WebSocket.OPEN) {
			return; // Already connected
		}

		const wsUrl = peerServerUrl().replace(/^http/, "ws");
		console.log(`🔌 Connecting to WebSocket: ${wsUrl}/ws`);

		websocket = new WebSocket(`${wsUrl}/ws`);

		websocket.onopen = () => {
			console.log("✅ WebSocket connected");
			setErrorMessage("");
		};

		websocket.onmessage = async (event) => {
			try {
				const message = JSON.parse(event.data);
				if (message.type === "offer") {
					console.log(`Received offer via WebSocket: ${message.data.offer_id}`);

					// Create answer
					const answer = await invoke<string>("create_webrtc_answer", {
						offer: message.data.sdp,
					});

					// Send answer back via WebSocket
					websocket?.send(
						JSON.stringify({
							type: "answer",
							data: {
								sdp: answer,
								offer_id: message.data.offer_id,
							},
						}),
					);

					console.log("✅ Answer sent via WebSocket");
				}
			} catch (error) {
				console.error("Failed to handle WebSocket message:", error);
				setErrorMessage(`WebSocket error: ${error}`);
			}
		};

		websocket.onerror = (error) => {
			console.error("WebSocket error:", error);
			setErrorMessage("WebSocket connection error");
		};

		websocket.onclose = () => {
			console.log("🔌 WebSocket disconnected");
			websocket = null;

			// Reconnect immediately if in real mode
			if (networkMode() === "real") {
				console.log("🔄 Reconnecting WebSocket...");
				connectWebSocket();
			}
		};
	}

	function disconnectWebSocket() {
		if (websocket) {
			websocket.close();
			websocket = null;
		}
	}

	onMount(async () => {
		try {
			const bundledPath = await invoke<string>("get_bundled_model_path");
			setModelPath(bundledPath);
		} catch (error) {
			console.log("No bundled model found, user must specify path:", error);
		}

		// Listen for network status updates from backend
		const unlisten = await listen<{
			connection_ok: boolean;
			rtt: number | null;
			timestamp: number;
		}>("network-status-update", (event) => {
			updateNetworkStatus(event.payload.connection_ok, event.payload.rtt);
		});

		onCleanup(() => {
			unlisten();
			disconnectWebSocket();
		});
	});

	async function initializeApplication() {
		try {
			// Initialize Whisper model
			if (!modelPath().trim()) {
				setErrorMessage("Please provide a valid model path");
				return;
			}

			await initializeWhisper(modelPath());

			// Initialize audio capture
			await audioService().initialize();
			audioService().onAudioChunkFloat32(async (chunk, captureTimestampMs) => {
				try {
					await processAudioChunk(chunk, captureTimestampMs);
				} catch (error) {
					console.error("Error processing audio chunk:", error);
				}
			});

			setIsInitialized(true);
			setRecordingStatus(true);
			setErrorMessage("");
		} catch (error) {
			console.error("Initialization error:", error);
			setErrorMessage(`Failed to initialize: ${error}`);
		}
	}

	function stopRecording() {
		audioService().stop();
		setRecordingStatus(false);
		setIsInitialized(false);
	}

	function handleClearTranscript() {
		clearTranscript();
	}

	async function handleNetworkModeChange(mode: NetworkMode) {
		setNetworkModeSignal(mode);
		await setNetworkMode(mode);

		if (mode === "real") {
			// Connect via WebSocket for push-based signaling
			connectWebSocket();
		} else {
			// Disconnect WebSocket and close WebRTC connection
			disconnectWebSocket();
			try {
				await invoke("close_webrtc_connection");
			} catch (error) {
				console.log("Error closing connection:", error);
			}
		}
	}

	async function toggleSimulatedConnection() {
		const newStatus = !isSimulatedConnected();
		setIsSimulatedConnected(newStatus);
		if (newStatus) {
			await invoke("mark_network_connected", { rtt: 50 });
			updateNetworkStatus(true, 50);
		} else {
			await invoke("mark_network_disconnected");
			updateNetworkStatus(false, null);
		}
	}

	onCleanup(() => {
		audioService().stop();
	});

	return (
		<main class="container">
			<h1>Dropped Transcript Monitor</h1>

			<div class="network-mode-selector">
				<h3>Network Monitoring Mode</h3>
				<p class="mode-description">
					<strong>Simulated:</strong> Manual control for testing.{" "}
					<strong>Real:</strong> Auto-connects to peer server at{" "}
					{peerServerUrl()}
				</p>
				<div class="radio-group">
					<label>
						<input
							type="radio"
							name="network-mode"
							value="simulated"
							checked={networkMode() === "simulated"}
							onChange={() => handleNetworkModeChange("simulated")}
						/>
						Simulated
					</label>
					<label>
						<input
							type="radio"
							name="network-mode"
							value="real"
							checked={networkMode() === "real"}
							onChange={() => handleNetworkModeChange("real")}
						/>
						Real WebRTC
					</label>
				</div>
			</div>

			<div class="network-status">
				<span
					class={`status-indicator ${
						transcriptStore().networkStatus ? "connected" : "disconnected"
					}`}
				>
					{transcriptStore().networkStatus ? "🟢 Connected" : "🔴 Disconnected"}
				</span>
				{transcriptStore().currentRtt !== null && (
					<span class="rtt-display">RTT: {transcriptStore().currentRtt}ms</span>
				)}
				<Show when={networkMode() === "simulated"}>
					<button
						type="button"
						onClick={toggleSimulatedConnection}
						class="toggle-button"
					>
						{isSimulatedConnected() ? "Disconnect" : "Connect"}
					</button>
				</Show>
			</div>

			{!isInitialized() && (
				<div class="setup-section">
					<div class="input-group">
						<label for="model-path">Whisper Model Path:</label>
						<input
							id="model-path"
							type="text"
							value={modelPath()}
							onInput={(e) => setModelPath(e.currentTarget.value)}
							placeholder="/path/to/whisper-model"
						/>
					</div>
					<button
						type="button"
						onClick={initializeApplication}
						class="start-button"
					>
						Start Recording
					</button>
				</div>
			)}

			{isInitialized() && (
				<div class="controls">
					<button type="button" onClick={stopRecording} class="stop-button">
						Stop Recording
					</button>
					<button
						type="button"
						onClick={handleClearTranscript}
						class="clear-button"
					>
						Clear Transcript
					</button>
				</div>
			)}

			{errorMessage() && <div class="error-message">{errorMessage()}</div>}

			<div class="transcript-container">
				<h2>Live Transcript</h2>
				<div class="transcript-display">
					<For each={transcriptStore().segments}>
						{(segment) => (
							<span
								class={`transcript-segment ${
									segment.wasDelivered ? "delivered" : "missed"
								} ${segment.isPartial ? "partial" : "final"}`}
								title={`${new Date(segment.timestamp * 1000).toLocaleTimeString()} - ${
									segment.wasDelivered ? "Delivered" : "Missed"
								}`}
							>
								{segment.text}{" "}
							</span>
						)}
					</For>
				</div>
			</div>

			<div class="legend">
				<h3>Legend:</h3>
				<div class="legend-item">
					<span class="legend-color delivered"></span>
					<span>Delivered (network OK)</span>
				</div>
				<div class="legend-item">
					<span class="legend-color missed"></span>
					<span>Missed (network drop)</span>
				</div>
			</div>
		</main>
	);
}

export default App;
