export class AudioCaptureService {
	private audioContext: AudioContext | null = null;
	private mediaStream: MediaStream | null = null;
	private processor: ScriptProcessorNode | null = null;
	private source: MediaStreamAudioSourceNode | null = null;
	private onAudioChunkCallback: ((chunk: Int16Array) => void) | null = null;

	async initialize(): Promise<void> {
		try {
			if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
				throw new Error(
					"Media devices API not available. Please ensure the app has microphone permissions enabled.",
				);
			}

			this.mediaStream = await navigator.mediaDevices.getUserMedia({
				audio: {
					sampleRate: 16000,
					channelCount: 1,
					echoCancellation: true,
					noiseSuppression: true,
				},
			});

			this.audioContext = new AudioContext({ sampleRate: 16000 });
			this.source = this.audioContext.createMediaStreamSource(this.mediaStream);

			// Create a script processor for capturing audio chunks
			// Buffer size: 4096 samples = ~256ms at 16kHz (meets <1s requirement)
			this.processor = this.audioContext.createScriptProcessor(4096, 1, 1);

			this.processor.onaudioprocess = (event) => {
				const inputData = event.inputBuffer.getChannelData(0);
				// Convert Float32Array to Int16Array for Vosk
				const int16Data = this.convertFloat32ToInt16(inputData);

				if (this.onAudioChunkCallback) {
					this.onAudioChunkCallback(int16Data);
				}
			};

			this.source.connect(this.processor);
			this.processor.connect(this.audioContext.destination);
		} catch (error) {
			console.error("Failed to initialize audio capture:", error);
			throw error;
		}
	}

	private convertFloat32ToInt16(float32Array: Float32Array): Int16Array {
		const int16Array = new Int16Array(float32Array.length);
		for (let i = 0; i < float32Array.length; i++) {
			const sample = Math.max(-1, Math.min(1, float32Array[i]));
			int16Array[i] = sample < 0 ? sample * 0x8000 : sample * 0x7fff;
		}
		return int16Array;
	}

	onAudioChunk(callback: (chunk: Int16Array) => void): void {
		this.onAudioChunkCallback = callback;
	}

	onAudioChunkFloat32(callback: (chunk: Float32Array) => void): void {
		if (this.processor) {
			this.processor.onaudioprocess = (event) => {
				const inputData = event.inputBuffer.getChannelData(0);
				const float32Data = new Float32Array(inputData);
				callback(float32Data);
			};
		}
	}

	stop(): void {
		if (this.processor) {
			this.processor.disconnect();
			this.processor = null;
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

		this.onAudioChunkCallback = null;
	}
}
