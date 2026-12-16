// Ambient worship pads synthesised with WebAudio. No samples, no framework deps.

export const PAD_KEYS = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"] as const;
export type PadKey = (typeof PAD_KEYS)[number];

export type Pads = {
  /** Fades the pad for `key` in (crossfading any other key out). Calling again with the same key does nothing. */
  play(key: PadKey): void;
  /** Fades everything out, then releases oscillators. */
  stop(): void;
  /** 0..1 master volume, applied smoothly. */
  setVolume(v: number): void;
  /** The key currently sounding or fading in, else null. */
  readonly current: PadKey | null;
};

const ATTACK_S = 3;
const RELEASE_S = 4;
const VOICE_LEVEL = 0.3; // per-voice peak, leaves headroom for the crossfade overlap
const DETUNE_CENTS = [-6, 0, 6];

/** Root, fifth and octave in Hz. Roots span A2 (110 Hz) up to G#3, equal temperament. */
export function padFrequencies(key: PadKey): number[] {
  const semis = (PAD_KEYS.indexOf(key) - PAD_KEYS.indexOf("A") + 12) % 12;
  const root = 110 * 2 ** (semis / 12);
  return [root, root * 2 ** (7 / 12), root * 2];
}

type Voice = { gain: GainNode; nodes: AudioNode[]; oscs: OscillatorNode[] };

export function createPads(): Pads {
  let ctx: AudioContext | null = null;
  let master: GainNode | null = null;
  let volume = 0.5;
  let current: PadKey | null = null;
  let active: Voice | null = null;

  function buildVoice(c: AudioContext, key: PadKey): Voice {
    const now = c.currentTime;
    const gain = c.createGain();
    gain.gain.setValueAtTime(0, now);
    gain.gain.linearRampToValueAtTime(VOICE_LEVEL, now + ATTACK_S);

    const filter = c.createBiquadFilter();
    filter.type = "lowpass";
    filter.frequency.value = 1100;
    filter.Q.value = 0.5;
    filter.connect(gain);
    gain.connect(master!);

    // Very slow sweep of the cutoff (about one cycle per 20 s).
    const lfo = c.createOscillator();
    lfo.frequency.value = 0.05;
    const lfoDepth = c.createGain();
    lfoDepth.gain.value = 250;
    lfo.connect(lfoDepth).connect(filter.frequency);
    lfo.start(now);

    const oscs: OscillatorNode[] = [lfo];
    const nodes: AudioNode[] = [filter, lfoDepth, gain];
    padFrequencies(key).forEach((freq, i) => {
      // Upper notes quieter so the root carries the pad.
      const noteGain = c.createGain();
      noteGain.gain.value = [0.5, 0.3, 0.2][i] ?? 0.2;
      noteGain.connect(filter);
      nodes.push(noteGain);
      DETUNE_CENTS.forEach((cents, j) => {
        const osc = c.createOscillator();
        osc.type = j === 1 ? "sine" : "triangle";
        osc.frequency.value = freq;
        osc.detune.value = cents;
        osc.connect(noteGain);
        osc.start(now);
        oscs.push(osc);
      });
    });
    return { gain, oscs, nodes };
  }

  function release(v: Voice) {
    const c = ctx!;
    const now = c.currentTime;
    v.gain.gain.cancelScheduledValues(now);
    v.gain.gain.setValueAtTime(v.gain.gain.value, now);
    v.gain.gain.linearRampToValueAtTime(0, now + RELEASE_S);
    setTimeout(
      () => {
        for (const o of v.oscs) {
          try {
            o.stop();
          } catch {
            // already stopped
          }
          o.disconnect();
        }
        for (const n of v.nodes) n.disconnect();
      },
      (RELEASE_S + 0.2) * 1000,
    );
  }

  return {
    play(key) {
      if (key === current) return;
      if (!ctx) {
        ctx = new AudioContext();
        master = ctx.createGain();
        master.gain.value = volume;
        master.connect(ctx.destination);
      }
      void ctx.resume();
      if (active) release(active);
      active = buildVoice(ctx, key);
      current = key;
    },
    stop() {
      if (active && ctx) release(active);
      active = null;
      current = null;
    },
    setVolume(v) {
      volume = Math.min(1, Math.max(0, v));
      if (ctx && master) master.gain.setTargetAtTime(volume, ctx.currentTime, 0.1);
    },
    get current() {
      return current;
    },
  };
}
