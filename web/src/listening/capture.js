/** How many samples to pass on at once: a tenth of a second at 16 kHz. */
const AT_ONCE = 1600;

/** Passes on the sound of the microphone as whole numbers of 16 bits. */
class Capture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.samples = new Int16Array(AT_ONCE);
    this.length = 0;
  }

  process([input]) {
    const channels = input.length;
    if (channels === 0) return true;
    for (let i = 0; i < input[0].length; i += 1) {
      let sample = 0;
      for (const channel of input) sample += channel[i] / channels;
      this.samples[this.length] = Math.max(-1, Math.min(1, sample)) * 32767;
      this.length += 1;
      if (this.length === AT_ONCE) {
        this.port.postMessage({ samples: this.samples, at: Date.now() }, [this.samples.buffer]);
        this.samples = new Int16Array(AT_ONCE);
        this.length = 0;
      }
    }
    return true;
  }
}

registerProcessor("capture", Capture);
