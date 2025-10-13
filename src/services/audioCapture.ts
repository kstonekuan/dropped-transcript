export class AudioCaptureService {
	// Configuration constants optimized for real-time transcription with tiny model
	// 3 seconds: Optimal for real-time (Whisper-Streaming benchmark: 3.3s latency)
	private readonly SAMPLE_RATE = 16000;
	private readonly CHUNK_DURATION_SEC = 3; // 3 seconds per chunk (true real-time)
	private readonly OVERLAP_DURATION_SEC = 1; // 1 second overlap prevents word splitting
	private readonly CHUNK_SIZE_SAMPLES =
		this.CHUNK_DURATION_SEC * this.SAMPLE_RATE;
	private readonly OVERLAP_SIZE_SAMPLES =
		this.OVERLAP_DURATION_SEC * this.SAMPLE_RATE;

	private audioContext: AudioContext | null = null;
	private mediaStream: MediaStream | null = null;
	private workletNode: AudioWorkletNode | null = null;
	private source: MediaStreamAudioSourceNode | null = null;
	private onAudioChunkFloat32Callback:
		| ((chunk: Float32Array, captureTimestampMs: number) => void)
		| null = null;

	// Audio buffering for proper Whisper chunking
	private audioBuffer: Float32Array[] = [];
	private previousChunkForOverlap: Float32Array | null = null;
	private totalBufferedSamples = 0;
	private currentChunkStartTime: number | null = null; // Timestamp when current chunk started

	async initialize(): Promise<void> {
		try {
			console.log("[AudioCapture] Starting initialization...");

			if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
				throw new Error(
					"Media devices API not available. Please ensure the app has microphone permissions enabled.",
				);
			}

			console.log("[AudioCapture] Requesting microphone access...");
			this.mediaStream = await navigator.mediaDevices.getUserMedia({
				audio: {
					sampleRate: this.SAMPLE_RATE,
					channelCount: 1,
					echoCancellation: true,
					noiseSuppression: true,
				},
			});
			console.log("[AudioCapture] Microphone access granted");

			this.audioContext = new AudioContext({ sampleRate: this.SAMPLE_RATE });
			this.source = this.audioContext.createMediaStreamSource(this.mediaStream);
			console.log(
				"[AudioCapture] AudioContext created, sample rate:",
				this.audioContext.sampleRate,
			);

			// Load and create AudioWorklet processor
			const workletUrl = new URL(
				"../audioProcessor.worklet.ts",
				import.meta.url,
			).href;
			console.log("[AudioCapture] Loading AudioWorklet...");
			await this.audioContext.audioWorklet.addModule(workletUrl);

			this.workletNode = new AudioWorkletNode(
				this.audioContext,
				"audio-capture-processor",
			);

			// Handle messages from the AudioWorklet
			this.workletNode.port.onmessage = (event: MessageEvent) => {
				const { type, data } = event.data;

				if (type === "initialized") {
					console.log("[AudioCapture] AudioWorklet processor ready");
				} else if (type === "audioData") {
					const audioData = new Float32Array(data);
					this.bufferAudioData(audioData);
				}
			};

			// Connect the audio graph
			this.source.connect(this.workletNode);
			this.workletNode.connect(this.audioContext.destination);
			console.log("[AudioCapture] Audio graph connected");

			// Resume AudioContext if suspended (required by browsers)
			if (this.audioContext.state === "suspended") {
				await this.audioContext.resume();
				console.log("[AudioCapture] AudioContext resumed");
			}

			console.log("[AudioCapture] Initialization complete!");
		} catch (error) {
			console.error("Failed to initialize audio capture:", error);
			throw error;
		}
	}

	private bufferAudioData(audioData: Float32Array): void {
		// Track when this chunk started (first audio data after previous chunk was sent)
		if (this.totalBufferedSamples === 0) {
			this.currentChunkStartTime = Date.now();
		}

		// Add new audio to buffer
		this.audioBuffer.push(audioData);
		this.totalBufferedSamples += audioData.length;

		// Process when we have enough audio (3 seconds)
		if (this.totalBufferedSamples >= this.CHUNK_SIZE_SAMPLES) {
			const secondsBuffered = this.totalBufferedSamples / this.SAMPLE_RATE;
			console.log(
				`[AudioCapture] ${secondsBuffered.toFixed(1)}s buffered, sending to transcription...`,
			);
			this.processBufferedAudio();
		}
	}

	private processBufferedAudio(): void {
		// Concatenate all buffered chunks into a single array
		const combinedBuffer = new Float32Array(this.totalBufferedSamples);
		let offset = 0;
		for (const chunk of this.audioBuffer) {
			combinedBuffer.set(chunk, offset);
			offset += chunk.length;
		}

		// Calculate capture timestamp accounting for overlap
		let captureTimestampMs = this.currentChunkStartTime || Date.now();

		// Add overlap from previous chunk to maintain context
		let audioToProcess: Float32Array;
		if (this.previousChunkForOverlap) {
			const overlapStart = Math.max(
				0,
				this.previousChunkForOverlap.length - this.OVERLAP_SIZE_SAMPLES,
			);
			const overlap = this.previousChunkForOverlap.slice(overlapStart);
			audioToProcess = new Float32Array(overlap.length + combinedBuffer.length);
			audioToProcess.set(overlap, 0);
			audioToProcess.set(combinedBuffer, overlap.length);

			// Adjust timestamp to account for overlap (overlap duration in milliseconds)
			const overlapDurationMs = (overlap.length / this.SAMPLE_RATE) * 1000;
			captureTimestampMs -= overlapDurationMs;
		} else {
			audioToProcess = combinedBuffer;
		}

		// Send to transcription callback with capture timestamp
		if (this.onAudioChunkFloat32Callback) {
			this.onAudioChunkFloat32Callback(audioToProcess, captureTimestampMs);
		}

		// Save current chunk for next overlap
		this.previousChunkForOverlap = combinedBuffer;

		// Clear buffer
		this.audioBuffer = [];
		this.totalBufferedSamples = 0;
		this.currentChunkStartTime = null;
	}

	onAudioChunkFloat32(
		callback: (chunk: Float32Array, captureTimestampMs: number) => void,
	): void {
		this.onAudioChunkFloat32Callback = callback;
	}

	stop(): void {
		if (this.workletNode) {
			this.workletNode.disconnect();
			this.workletNode.port.close();
			this.workletNode = null;
		}

		if (this.source) {
			this.source.disconnect();
			this.source = null;
		}

		if (this.mediaStream) {
			this.mediaStream.getTracks().forEach((track) => {
				track.stop();
			});
			this.mediaStream = null;
		}

		if (this.audioContext) {
			this.audioContext.close();
			this.audioContext = null;
		}

		// Clear buffering state
		this.audioBuffer = [];
		this.previousChunkForOverlap = null;
		this.totalBufferedSamples = 0;
		this.currentChunkStartTime = null;
		this.onAudioChunkFloat32Callback = null;
	}
}
