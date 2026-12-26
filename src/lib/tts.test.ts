import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { chunkTtsText, listTtsVoices, pickPreferredVoice, speakTts, stopTts } from "./tts";
import * as mobile from "./mobile";
import * as typedCall from "./typed-call";

vi.mock("./mobile", async () => {
  const actual = await vi.importActual<typeof import("./mobile")>("./mobile");
  return { ...actual, isAndroid: vi.fn(() => false) };
});

vi.mock("./typed-call", async () => {
  const actual = await vi.importActual<typeof import("./typed-call")>("./typed-call");
  return { ...actual, call: vi.fn() };
});

describe("unified offline TTS", () => {
  const originalSynth = window.speechSynthesis;
  const originalUtterance = (globalThis as { SpeechSynthesisUtterance?: unknown }).SpeechSynthesisUtterance;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(mobile.isAndroid).mockReturnValue(false);
  });

  afterEach(() => {
    Object.defineProperty(window, "speechSynthesis", { value: originalSynth, configurable: true });
    (globalThis as { SpeechSynthesisUtterance?: unknown }).SpeechSynthesisUtterance = originalUtterance;
  });

  it("chunks long text along sentence boundaries without dropping content", () => {
    expect(chunkTtsText("   ")).toEqual([]);
    const input = Array.from({ length: 18 }, (_, i) => `Cümle numarası ${i + 1} burada sona erer.`).join(" ");
    const chunks = chunkTtsText(input, 120);
    expect(chunks.length).toBeGreaterThan(2);
    expect(chunks.every((c) => c.length <= 120)).toBe(true);
    expect(chunks.join(" ")).toBe(input);
  });

  it("strongly prefers offline/local voices over remote voices for the same locale", () => {
    const picked = pickPreferredVoice(
      [
        { name: "Cloud TR", lang: "tr-TR", localService: false },
        { name: "Local EN", lang: "en-US", localService: true },
        { name: "Local TR", lang: "tr-TR", localService: true },
      ],
      "tr-TR",
    );
    expect(picked?.name).toBe("Local TR");

    const localFallback = pickPreferredVoice(
      [
        { name: "Cloud TR", lang: "tr-TR", localService: false },
        { name: "Local EN", lang: "en-US", localService: true },
      ],
      "tr-TR",
    );
    expect(localFallback?.name).toBe("Local EN");
  });

  it("plays chunks sequentially via Web Speech API and stops cleanly", async () => {
    const utterances: Array<{ text: string; lang: string; rate: number; onend?: () => void }> = [];
    const cancel = vi.fn();
    const speak = vi.fn((u: { text: string; lang: string; rate: number; onend?: () => void }) => {
      utterances.push(u);
    });
    Object.defineProperty(window, "speechSynthesis", {
      configurable: true,
      value: {
        cancel,
        speak,
        pause: vi.fn(),
        resume: vi.fn(),
        paused: false,
        getVoices: () => [{ name: "Offline TR", lang: "tr-TR", localService: true }],
      },
    });
    class FakeUtterance {
      text: string;
      lang = "";
      rate = 1;
      voice: unknown = null;
      onend: (() => void) | null = null;
      onerror: (() => void) | null = null;
      constructor(text: string) {
        this.text = text;
      }
    }
    (globalThis as { SpeechSynthesisUtterance?: unknown }).SpeechSynthesisUtterance = FakeUtterance;

    const onStart = vi.fn();
    const onEnd = vi.fn();
    const text = "Birinci cümle burada biter. İkinci cümle burada başlar. ".repeat(10);
    await speakTts(text, { lang: "tr-TR", rate: 1.5, onStart, onEnd });

    expect(cancel).toHaveBeenCalledTimes(1);
    expect(onStart).toHaveBeenCalledTimes(1);
    expect(utterances.length).toBe(1);
    expect(utterances[0]?.rate).toBe(1.5);
    utterances[0]?.onend?.();
    expect(utterances.length).toBe(2);
    stopTts();
    utterances[1]?.onend?.();
    expect(utterances.length).toBe(2);
    expect(onEnd).not.toHaveBeenCalled();
  });

  it("delegates to Android IPC without firing premature onEnd", async () => {
    vi.mocked(mobile.isAndroid).mockReturnValue(true);
    vi.mocked(typedCall.call).mockResolvedValueOnce(undefined);
    vi.mocked(typedCall.call).mockResolvedValueOnce([{ name: "tr-offline", locale: "tr-TR", offline: true }]);
    vi.mocked(typedCall.call).mockResolvedValueOnce(undefined);

    const onStart = vi.fn();
    const onEnd = vi.fn();
    await speakTts("Merhaba OmniOffice", { lang: "tr-TR", rate: 1.25, onStart, onEnd });
    expect(onStart).toHaveBeenCalledTimes(1);
    expect(onEnd).not.toHaveBeenCalled();
    expect(typedCall.call).toHaveBeenCalledTimes(1);

    const voices = await listTtsVoices();
    expect(voices).toEqual([{ name: "tr-offline", locale: "tr-TR", offline: true }]);

    stopTts();
    expect(typedCall.call).toHaveBeenCalledTimes(3);
  });
});
