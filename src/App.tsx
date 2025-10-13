import { invoke } from "@tauri-apps/api/core";
import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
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
import "./App.css";

type NetworkMode = "simulated" | "real";

function App() {
	const [transcriptStore] = useTranscriptStore();
	const [audioService] = createSignal(new AudioCaptureService());
	const [isInitialized, setIsInitialized] = createSignal(false);
	const [errorMessage, setErrorMessage] = createSignal("");
	const [modelPath, setModelPath] = createSignal("");
	const [networkMode, setNetworkModeSignal] =
		createSignal<NetworkMode>("simulated");
	const [showWebRTCSetup, setShowWebRTCSetup] = createSignal(false);
	const [sdpOffer, setSdpOffer] = createSignal("");
	const [sdpAnswer, setSdpAnswer] = createSignal("");
	const [webrtcStatus, setWebrtcStatus] = createSignal("");
	const [isSimulatedConnected, setIsSimulatedConnected] = createSignal(false);

	onMount(async () => {
		try {
			const bundledPath = await invoke<string>("get_bundled_model_path");
			setModelPath(bundledPath);
		} catch (error) {
			console.log("No bundled model found, user must specify path:", error);
		}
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
			setShowWebRTCSetup(true);
		} else {
			setShowWebRTCSetup(false);
		}
	}

	async function handleCreateOffer() {
		try {
			setWebrtcStatus("Creating offer...");
			const offer = await invoke<string>("create_webrtc_offer");
			setSdpOffer(offer);
			setWebrtcStatus(
				"Offer created. Share with peer and paste their answer below.",
			);
		} catch (error) {
			setWebrtcStatus(`Error: ${error}`);
		}
	}

	async function handleCreateAnswer() {
		try {
			setWebrtcStatus("Creating answer...");
			const answer = await invoke<string>("create_webrtc_answer", {
				offer: sdpOffer(),
			});
			setSdpAnswer(answer);
			setWebrtcStatus("Answer created. Share with peer.");
		} catch (error) {
			setWebrtcStatus(`Error: ${error}`);
		}
	}

	async function handleSetAnswer() {
		try {
			setWebrtcStatus("Setting answer...");
			await invoke("set_webrtc_answer", { answer: sdpAnswer() });
			setWebrtcStatus("Connected! Heartbeat monitoring active.");
		} catch (error) {
			setWebrtcStatus(`Error: ${error}`);
		}
	}

	async function handleCloseConnection() {
		try {
			await invoke("close_webrtc_connection");
			setWebrtcStatus("Connection closed");
			setSdpOffer("");
			setSdpAnswer("");
		} catch (error) {
			setWebrtcStatus(`Error: ${error}`);
		}
	}

	function copyToClipboard(text: string) {
		navigator.clipboard.writeText(text);
		setWebrtcStatus("Copied to clipboard!");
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
				<h3>Network Monitoring Mode:</h3>
				<div class="radio-group">
					<label>
						<input
							type="radio"
							name="network-mode"
							value="simulated"
							checked={networkMode() === "simulated"}
							onChange={() => handleNetworkModeChange("simulated")}
						/>
						Simulated (for testing)
					</label>
					<label>
						<input
							type="radio"
							name="network-mode"
							value="real"
							checked={networkMode() === "real"}
							onChange={() => handleNetworkModeChange("real")}
						/>
						Real WebRTC Connection
					</label>
				</div>
			</div>

			<Show when={showWebRTCSetup()}>
				<div class="webrtc-setup">
					<h3>WebRTC Connection Setup</h3>
					<p class="webrtc-instructions">
						To establish a peer-to-peer connection, you need to exchange SDP
						offers/answers with another instance of this app.
					</p>

					<div class="webrtc-section">
						<h4>Option 1: Create Offer (You initiate)</h4>
						<button
							type="button"
							onClick={handleCreateOffer}
							class="webrtc-button"
						>
							Create Offer
						</button>
						<Show when={sdpOffer()}>
							<div class="sdp-display">
								<label for="offer-display">Your Offer (share with peer):</label>
								<textarea
									id="offer-display"
									readonly
									value={sdpOffer()}
									rows={4}
								/>
								<button
									type="button"
									onClick={() => copyToClipboard(sdpOffer())}
									class="copy-button"
								>
									Copy
								</button>
							</div>
							<div class="sdp-input">
								<label for="answer-input">Paste Peer's Answer:</label>
								<textarea
									id="answer-input"
									value={sdpAnswer()}
									onInput={(e) => setSdpAnswer(e.currentTarget.value)}
									rows={4}
									placeholder="Paste SDP answer from peer here"
								/>
								<button
									type="button"
									onClick={handleSetAnswer}
									class="webrtc-button"
								>
									Connect
								</button>
							</div>
						</Show>
					</div>

					<div class="webrtc-section">
						<h4>Option 2: Answer Offer (Peer initiates)</h4>
						<div class="sdp-input">
							<label for="offer-input">Paste Peer's Offer:</label>
							<textarea
								id="offer-input"
								value={sdpOffer()}
								onInput={(e) => setSdpOffer(e.currentTarget.value)}
								rows={4}
								placeholder="Paste SDP offer from peer here"
							/>
							<button
								type="button"
								onClick={handleCreateAnswer}
								class="webrtc-button"
							>
								Create Answer
							</button>
						</div>
						<Show when={sdpAnswer()}>
							<div class="sdp-display">
								<label for="answer-display">
									Your Answer (share with peer):
								</label>
								<textarea
									id="answer-display"
									readonly
									value={sdpAnswer()}
									rows={4}
								/>
								<button
									type="button"
									onClick={() => copyToClipboard(sdpAnswer())}
									class="copy-button"
								>
									Copy
								</button>
							</div>
						</Show>
					</div>

					<Show when={webrtcStatus()}>
						<div class="webrtc-status">{webrtcStatus()}</div>
					</Show>

					<button
						type="button"
						onClick={handleCloseConnection}
						class="close-button"
					>
						Close Connection
					</button>
				</div>
			</Show>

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
