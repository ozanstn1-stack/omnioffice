/**
 * Unified offline Text-to-Speech engine for Reader and Writer.
 *
 * On Android it delegates to the native `TextToSpeech` plugin bridge
 * (`android_tts.rs` -> `TtsPlugin.kt`). On desktop it uses Web Speech API,
 * preferring local/offline voices (`localService === true`) and chunking long
 * documents into sentence-safe segments so WebView never truncates speech.
 */
import { isAndroid } from "./mobile";
import { clampSpeechRate, speechSupported, type SpeechWindow } from "./reader-text";
import { call } from "./typed-call";

export interface TtsVoiceInfo {
  name: string;
  locale: string;
  offline: boolean;
}

export interface SpeakOptions {
  lang?: string;
  rate?: number;
  voiceName?: string;
  onStart?: () => void;
  onEnd?: () => void;
  onError?: (reason: string) => void;
}

export const TTS_CHUNK_SIZE = 320;

let activeRunId = 0;

/** Splits text into bounded sentence-friendly chunks without dropping words. */
export function chunkTtsText(raw: string, maxLen = TTS_CHUNK_SIZE): string[] {
  const normalized = raw.replace(/\s+/g, " ").trim();
  if (!normalized) return [];
  const limit = Math.max(40, Math.floor(maxLen));
  if (normalized.length <= limit) return [normalized];

  const chunks: string[] = [];
  const sentences = normalized.split(/(?<=[.!?…;:])\s+/);
  let current = "";
  for (const sentence of sentences) {
    if (!sentence) continue;
    if (sentence.length > limit) {
      if (current) {
        chunks.push(current.trim());
        current = "";
      }
      let cursor = 0;
      while (cursor < sentence.length) {
        let end = Math.min(sentence.length, cursor + limit);
        if (end < sentence.length) {
          const space = sentence.lastIndexOf(" ", end);
          if (space > cursor + 20) end = space;
        }
        chunks.push(sentence.slice(cursor, end).trim());
        cursor = end;
      }
      continue;
    }
    const candidate = current ? `${current} ${sentence}` : sentence;
    if (candidate.length <= limit) {
      current = candidate;
    } else {
      if (current) chunks.push(current.trim());
      current = sentence;
    }
  }
  if (current.trim()) chunks.push(current.trim());
  return chunks.filter(Boolean);
}

/** Picks the best voice matching `lang`, strongly preferring offline/local voices. */
export function pickPreferredVoice<T extends { name: string; lang: string; localService?: boolean }>(
  voices: readonly T[],
  lang: string,
  preferredName?: string,
): T | undefined {
  if (preferredName) {
    const exact = voices.find((v) => v.name === preferredName);
    if (exact) return exact;
  }
  const target = lang.toLowerCase().replace(/_/g, "-");
  const primary = target.split("-")[0] ?? "tr";
  const scored = voices.map((voice) => {
    const vl = voice.lang.toLowerCase().replace(/_/g, "-");
    let score = 0;
    if (voice.localService) score += 100;
    if (vl === target) score += 40;
    else if (vl.startsWith(`${primary}-`) || vl === primary) score += 20;
    return { voice, score };
  });
  scored.sort((a, b) => b.score - a.score);
  return scored[0]?.score ? scored[0].voice : voices[0];
}

export function ttsSupported(): boolean {
  if (isAndroid()) return true;
  if (typeof window === "undefined") return false;
  return speechSupported(window as unknown as SpeechWindow);
}

export async function listTtsVoices(): Promise<TtsVoiceInfo[]> {
  if (isAndroid()) {
    try {
      const voices = await call((c) => c.ttsVoices());
      return voices.map((v) => ({ name: v.name, locale: v.locale, offline: v.offline }));
    } catch {
      return [];
    }
  }
  if (typeof window === "undefined" || !window.speechSynthesis?.getVoices) return [];
  return window.speechSynthesis.getVoices().map((v) => ({
    name: v.name,
    locale: v.lang,
    offline: Boolean(v.localService),
  }));
}

export function stopTts(): void {
  activeRunId += 1;
  if (isAndroid()) {
    void call((c) => c.ttsStop()).catch(() => undefined);
    return;
  }
  if (typeof window !== "undefined") {
    window.speechSynthesis?.cancel();
  }
}

export function pauseTts(): void {
  if (isAndroid()) {
    stopTts();
    return;
  }
  if (typeof window !== "undefined") {
    window.speechSynthesis?.pause();
  }
}

export function resumeTts(): void {
  if (isAndroid()) return;
  if (typeof window !== "undefined") {
    window.speechSynthesis?.resume();
  }
}

export function isTtsPaused(): boolean {
  if (isAndroid() || typeof window === "undefined") return false;
  return Boolean(window.speechSynthesis?.paused);
}

export async function speakTts(text: string, options: SpeakOptions = {}): Promise<void> {
  const chunks = chunkTtsText(text);
  if (chunks.length === 0) {
    options.onError?.("empty");
    return;
  }
  const runId = ++activeRunId;
  const lang = options.lang ?? "tr-TR";
  const rate = clampSpeechRate(options.rate ?? 1);

  if (isAndroid()) {
    try {
      options.onStart?.();
      await call((c) => c.ttsSpeak(chunks.join(" "), lang, rate));
    } catch (err) {
      if (runId === activeRunId) options.onError?.(err instanceof Error ? err.message : String(err));
    }
    return;
  }

  if (typeof window === "undefined" || !speechSupported(window as unknown as SpeechWindow)) {
    options.onError?.("unsupported");
    return;
  }

  window.speechSynthesis.cancel();
  const availableVoices = window.speechSynthesis.getVoices?.() ?? [];
  const chosen = pickPreferredVoice(availableVoices, lang, options.voiceName);
  options.onStart?.();

  let index = 0;
  const speakNext = () => {
    if (runId !== activeRunId) return;
    if (index >= chunks.length) {
      options.onEnd?.();
      return;
    }
    const utterance = new SpeechSynthesisUtterance(chunks[index]!);
    index += 1;
    utterance.lang = chosen?.lang ?? lang;
    utterance.rate = rate;
    if (chosen) utterance.voice = chosen;
    utterance.onend = () => speakNext();
    utterance.onerror = () => {
      if (runId === activeRunId) options.onError?.("speech_error");
    };
    window.speechSynthesis.speak(utterance);
  };
  speakNext();
}
