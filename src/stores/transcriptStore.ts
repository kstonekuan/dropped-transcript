import { invoke } from "@tauri-apps/api/core";
import { createSignal } from "solid-js";

export interface TranscriptSegment {
	id: string;
	text: string;
	timestamp: number;
	isPartial: boolean;
	wasDelivered: boolean; // true if network was OK when segment was processed
	networkStatusAtCapture: boolean; // network status at the time of capture
	start_time_cs: number; // segment start time in centiseconds (10ms units)
	end_time_cs: number; // segment end time in centiseconds
}

export interface TranscriptStore {
	segments: TranscriptSegment[];
	isRecording: boolean;
	networkStatus: boolean;
	currentRtt: number | null;
}

// Helper function to calculate overlap percentage between two time ranges
function calculateOverlapPercentage(
	start1_cs: number,
	end1_cs: number,
	start2_cs: number,
	end2_cs: number,
): number {
	// No overlap if ranges don't intersect
	if (end1_cs <= start2_cs || end2_cs <= start1_cs) {
		return 0;
	}

	// Calculate overlap duration
	const overlapStart = Math.max(start1_cs, start2_cs);
	const overlapEnd = Math.min(end1_cs, end2_cs);
	const overlapDuration = overlapEnd - overlapStart;

	// Calculate percentage relative to the shorter segment
	const duration1 = end1_cs - start1_cs;
	const duration2 = end2_cs - start2_cs;
	const shorterDuration = Math.min(duration1, duration2);

	return (overlapDuration / shorterDuration) * 100;
}

// Helper function to check if a segment is a duplicate
function isDuplicateSegment(
	newSegment: { start_time_cs: number; end_time_cs: number; text: string },
	existingSegments: TranscriptSegment[],
	overlapThreshold: number = 50, // 50% overlap indicates duplicate
): boolean {
	// Check against recent segments (last 10 for efficiency)
	const recentSegments = existingSegments.slice(-10);

	for (const existing of recentSegments) {
		const overlapPercentage = calculateOverlapPercentage(
			newSegment.start_time_cs,
			newSegment.end_time_cs,
			existing.start_time_cs,
			existing.end_time_cs,
		);

		// If there's significant overlap, consider it a duplicate
		if (overlapPercentage >= overlapThreshold) {
			return true;
		}
	}

	return false;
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
	start_time_cs: number,
	end_time_cs: number,
): void {
	if (!text.trim()) return;

	const segment: TranscriptSegment = {
		id: `${timestamp}-${Math.random()}`,
		text,
		timestamp,
		isPartial,
		wasDelivered: networkStatus,
		networkStatusAtCapture: networkStatus,
		start_time_cs,
		end_time_cs,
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

export async function processAudioChunk(
	pcmF32: Float32Array,
	captureTimestampMs: number,
): Promise<void> {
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
				start_time_cs: number;
				end_time_cs: number;
			}>;
			network_status: {
				connection_ok: boolean;
				rtt: number | null;
				timestamp: number;
			};
		}>("transcribe_audio_chunk", {
			pcmF32: Array.from(pcmF32),
			captureTimestampMs: captureTimestampMs,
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

		// Add transcript segments with deduplication
		const currentSegments = transcriptStore().segments;
		let addedCount = 0;
		let duplicateCount = 0;

		for (const segment of result.segments) {
			if (segment.text.trim()) {
				// Check if this segment is a duplicate
				if (
					isDuplicateSegment(
						{
							start_time_cs: segment.start_time_cs,
							end_time_cs: segment.end_time_cs,
							text: segment.text,
						},
						currentSegments,
					)
				) {
					duplicateCount++;
					console.log(
						`[Transcription] Skipping duplicate segment: "${segment.text}"`,
					);
					continue;
				}

				console.log("[Transcription] Segment:", segment.text);
				addTranscriptSegment(
					segment.text,
					segment.timestamp,
					false, // not partial anymore with whisper-rs
					segment.was_delivered,
					segment.start_time_cs,
					segment.end_time_cs,
				);
				addedCount++;
			}
		}

		if (duplicateCount > 0) {
			console.log(
				`[Transcription] Filtered out ${duplicateCount} duplicate segments, added ${addedCount} new segments`,
			);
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
