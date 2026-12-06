import { describe, expect, it } from "vitest";
import {
  clearThumbCache,
  getCachedThumb,
  MAX_PREVIEW_REQUESTS,
  MAX_THUMB_CACHE_ENTRIES,
  MAX_THUMB_REQUESTS,
  rememberThumb,
  sharedPreviewQueue,
  sharedThumbQueue,
  thumbCacheKey,
} from "./thumb-cache";
import { TileRequestQueue } from "./tiles";
import type { Thumbnail } from "./types";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("thumb-cache", () => {
  it("isolates keys across path, page, size, and refreshedAt", () => {
    const keys = new Set([
      thumbCacheKey("a.pdf", 1, 200, 0),
      thumbCacheKey("b.pdf", 1, 200, 0),
      thumbCacheKey("a.pdf", 2, 200, 0),
      thumbCacheKey("a.pdf", 1, 400, 0),
      thumbCacheKey("a.pdf", 1, 200, 1),
    ]);
    expect(keys.size).toBe(5);
  });

  it("evicts least recently used entries and promotes hits", () => {
    clearThumbCache();
    for (let i = 0; i < MAX_THUMB_CACHE_ENTRIES; i += 1) {
      rememberThumb(thumbCacheKey("doc.pdf", i + 1, 200, 0), `data:${i + 1}`);
    }
    const firstKey = thumbCacheKey("doc.pdf", 1, 200, 0);
    const secondKey = thumbCacheKey("doc.pdf", 2, 200, 0);
    // Touch the first key so the second becomes the oldest.
    expect(getCachedThumb(firstKey)).toBe("data:1");

    rememberThumb(thumbCacheKey("doc.pdf", MAX_THUMB_CACHE_ENTRIES + 1, 200, 0), "data:new");
    expect(getCachedThumb(firstKey)).toBe("data:1");
    expect(getCachedThumb(secondKey)).toBeUndefined();
  });

  it("bounds concurrent thumbnail and preview requests and drops cancelled waiting work", async () => {
    expect(sharedThumbQueue).toBeInstanceOf(TileRequestQueue);
    expect(sharedPreviewQueue).toBeInstanceOf(TileRequestQueue);
    expect(MAX_THUMB_REQUESTS).toBe(4);
    expect(MAX_PREVIEW_REQUESTS).toBe(3);

    const queue = new TileRequestQueue<Thumbnail>(2);
    const d1 = deferred<Thumbnail>();
    const d2 = deferred<Thumbnail>();
    let startedThird = false;
    let startedFourth = false;

    const r1 = queue.request("k1", () => d1.promise);
    const r2 = queue.request("k2", () => d2.promise);
    const r3 = queue.request("k3", async () => {
      startedThird = true;
      return { dataUrl: "3", width: 10, height: 10 };
    });
    const r4 = queue.request("k4", async () => {
      startedFourth = true;
      return { dataUrl: "4", width: 10, height: 10 };
    });

    expect(queue.inFlight).toBe(2);
    expect(queue.pending).toBe(2);

    // Scrolling past k3 cancels it before it ever starts.
    r3.cancel();
    expect(queue.pending).toBe(1);

    d1.resolve({ dataUrl: "1", width: 10, height: 10 });
    d2.resolve({ dataUrl: "2", width: 10, height: 10 });
    await expect(r1.promise).resolves.toEqual({ dataUrl: "1", width: 10, height: 10 });
    await expect(r2.promise).resolves.toEqual({ dataUrl: "2", width: 10, height: 10 });
    await expect(r4.promise).resolves.toEqual({ dataUrl: "4", width: 10, height: 10 });

    expect(startedThird).toBe(false);
    expect(startedFourth).toBe(true);
  });
});
