import { invoke } from "@tauri-apps/api/core";
import { createSignal, For, onCleanup, onMount } from "solid-js";
import { AudioCaptureService } from "./services/audioCapture";
import {
	clearTranscript,
	initializeWhisper,
	processAudioChunk,
	setRecordingStatus,
	useTranscriptStore,
} from "./stores/transcriptStore";
import "./App.css";

function App() {
	const [transcriptStore] = useTranscriptStore();
	const [audioService] = createSignal(new AudioCaptureService());
	const [isInitialized, setIsInitialized] = createSignal(false);
	const [errorMessage, setErrorMessage] = createSignal("");
	const [modelPath, setModelPath] = createSignal("");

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
			audioService().onAudioChunkFloat32(async (chunk) => {
				try {
					await processAudioChunk(chunk);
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

	onCleanup(() => {
		audioService().stop();
	});

	return (
		<main class="container">
			<h1>Dropped Transcript Monitor</h1>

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
