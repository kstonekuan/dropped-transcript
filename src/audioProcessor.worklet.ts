// AudioWorklet processor for capturing audio chunks
// Runs in separate audio thread for optimal performance

// Type declarations for AudioWorklet global scope
declare const AudioWorkletProcessor: {
	prototype: AudioWorkletProcessor;
	new (): AudioWorkletProcessor;
};

declare function registerProcessor(
	name: string,
	processorCtor: new () => AudioWorkletProcessor,
): void;

interface AudioWorkletProcessor {
	readonly port: MessagePort;
	process(
		inputs: Float32Array[][],
		outputs: Float32Array[][],
		parameters: Record<string, Float32Array>,
	): boolean;
}

class AudioCaptureProcessor extends AudioWorkletProcessor {
	constructor() {
		super();
		// Notify main thread that processor is ready
		this.port.postMessage({ type: "initialized" });
	}

	process(
		inputs: Float32Array[][],
		_outputs: Float32Array[][],
		_parameters: Record<string, Float32Array>,
	): boolean {
		const input = inputs[0];

		if (input && input.length > 0) {
			const channelData = input[0];

			if (channelData && channelData.length > 0) {
				// Send audio data to main thread
				this.port.postMessage({
					type: "audioData",
					data: channelData,
				});
			}
		}

		// Return true to keep the processor alive
		return true;
	}
}

registerProcessor("audio-capture-processor", AudioCaptureProcessor);
