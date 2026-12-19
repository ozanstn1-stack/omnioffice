import { beforeEach, describe, expect, it } from "vitest";
import { READER_PREFS_KEY, clearReaderPrefs, readReaderPrefs, writeReaderPrefs } from "./reader-prefs";

describe("reader-prefs", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("reads, merges, validates, and clears path-free reader view preferences", () => {
    expect(readReaderPrefs()).toEqual({});
    writeReaderPrefs({ theme: "sepia", layoutMode: "spread", coverAlone: false });
    expect(readReaderPrefs()).toEqual({ theme: "sepia", layoutMode: "spread", coverAlone: false });
    writeReaderPrefs({ theme: "night" });
    expect(readReaderPrefs()).toEqual({ theme: "night", layoutMode: "spread", coverAlone: false });
    window.localStorage.setItem(
      READER_PREFS_KEY,
      JSON.stringify({ theme: "bogus", layoutMode: "invalid", coverAlone: "nope", path: "C:/secret.pdf" }),
    );
    expect(readReaderPrefs()).toEqual({});
    clearReaderPrefs();
    expect(window.localStorage.getItem(READER_PREFS_KEY)).toBeNull();
  });
});
