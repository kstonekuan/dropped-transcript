import { invoke } from "@tauri-apps/api/core";
import { createSignal } from "solid-js";

export interface TranscriptSegment {
	id: string;
	text: string;
	timestamp: number;
	isPartial: boolean;
	wasDelivered: boolean; // true if network was OK when segment was processed
	networkStatusAtCapture: boolean; // network status at the time of capture
}

export interface TranscriptStore {
	segments: TranscriptSegment[];
	isRecording: boolean;
	networkStatus: boolean;
	currentRtt: number | null;
}

const [transcriptStore, setTranscriptStore] = createSignal<TranscriptStore>({
	segments: [],
	isRecording: false,
	networkStatus: false,
	currentRtt: null,
});

export function useTranscriptStore() {
	return [transcriptStore, setTranscriptStore] as const;
}

export function addTranscriptSegment(
	text: string,
	timestamp: number,
	isPartial: boolean,
	networkStatus: boolean,
): void {
	if (!text.trim()) return;

	const segment: TranscriptSegment = {
		id: `${timestamp}-${Math.random()}`,
		text,
		timestamp,
		isPartial,
		wasDelivered: networkStatus,
		networkStatusAtCapture: networkStatus,
	};

	setTranscriptStore((prev) => ({
		...prev,
		segments: [...prev.segments, segment],
	}));
}

export function updateLastSegment(
	text: string,
	isPartial: boolean,
	networkStatus: boolean,
): void {
	setTranscriptStore((prev) => {
		const segments = [...prev.segments];
		if (segments.length > 0) {
			const lastSegment = segments[segments.length - 1];
			segments[segments.length - 1] = {
				...lastSegment,
				text,
				isPartial,
				wasDelivered: networkStatus,
				networkStatusAtCapture: networkStatus,
			};
		}
		return { ...prev, segments };
	});
}

export function setRecordingStatus(isRecording: boolean): void {
	setTranscriptStore((prev) => ({
		...prev,
		isRecording,
	}));
}

export function updateNetworkStatus(
	connectionOk: boolean,
	rtt: number | null,
): void {
	setTranscriptStore((prev) => ({
		...prev,
		networkStatus: connectionOk,
		currentRtt: rtt,
	}));
}

export function clearTranscript(): void {
	setTranscriptStore({
		segments: [],
		isRecording: false,
		networkStatus: false,
		currentRtt: null,
	});
}

export async function processAudioChunk(pcmF32: Float32Array): Promise<void> {
	try {
		const audioLengthSec = pcmF32.length / 16000;
		console.log(
			`[Transcription] Starting transcription of ${audioLengthSec.toFixed(1)}s audio (${pcmF32.length} samples)...`,
		);
		const startTime = performance.now();

		const result = await invoke<{
			segments: Array<{
				text: string;
				timestamp: number;
				was_delivered: boolean;
			}>;
			network_status: {
				connection_ok: boolean;
				rtt: number | null;
				timestamp: number;
			};
		}>("transcribe_audio_chunk", {
			pcmF32: Array.from(pcmF32),
		});

		const elapsedMs = performance.now() - startTime;
		const elapsedSec = elapsedMs / 1000;
		const realtimeFactor = audioLengthSec / elapsedSec;

		console.log(
			`[Transcription] Completed in ${elapsedSec.toFixed(2)}s (${realtimeFactor.toFixed(2)}x realtime) - ${result.segments.length} segments`,
		);

		// Update network status
		updateNetworkStatus(
			result.network_status.connection_ok,
			result.network_status.rtt,
		);

		// Add transcript segments
		for (const segment of result.segments) {
			if (segment.text.trim()) {
				console.log("[Transcription] Segment:", segment.text);
				addTranscriptSegment(
					segment.text,
					segment.timestamp,
					false, // not partial anymore with whisper-rs
					segment.was_delivered,
				);
			}
		}
	} catch (error) {
		console.error("Failed to process audio chunk:", error);
	}
}

export async function initializeWhisper(modelPath: string): Promise<void> {
	try {
		await invoke("initialize_whisper", { modelPath });
	} catch (error) {
		console.error("Failed to initialize Whisper:", error);
		throw error;
	}
}

export async function setNetworkMode(
	mode: "simulated" | "real",
): Promise<void> {
	try {
		await invoke("set_network_mode", { mode });
	} catch (error) {
		console.error("Failed to set network mode:", error);
		throw error;
	}
}
