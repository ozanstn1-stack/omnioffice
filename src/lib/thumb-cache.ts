import { TileRequestQueue, rememberTile } from "./tiles";
import type { Thumbnail } from "./types";

/** Thumbnails cached in memory across Organize/Split/PageTools, LRU-evicted. */
export const MAX_THUMB_CACHE_ENTRIES = 120;
/** Concurrent thumbnail renders allowed across the grid; queued ones cancel on scroll. */
export const MAX_THUMB_REQUESTS = 4;
/** Concurrent Reader page preview renders allowed; queued ones cancel on scroll/zoom. */
export const MAX_PREVIEW_REQUESTS = 3;

const thumbCache = new Map<string, string>();

export function thumbCacheKey(path: string, page: number, size: number, refreshedAt: number): string {
  return `${path}|${page}|${size}|${refreshedAt}`;
}

export function peekCachedThumb(key: string): string | undefined {
  return thumbCache.get(key);
}

export function getCachedThumb(key: string): string | undefined {
  const value = thumbCache.get(key);
  if (value !== undefined) {
    rememberTile(thumbCache, key, value, MAX_THUMB_CACHE_ENTRIES);
  }
  return value;
}

export function rememberThumb(key: string, dataUrl: string): void {
  rememberTile(thumbCache, key, dataUrl, MAX_THUMB_CACHE_ENTRIES);
}

export function clearThumbCache(): void {
  thumbCache.clear();
}

export const sharedThumbQueue = new TileRequestQueue<Thumbnail>(MAX_THUMB_REQUESTS);
export const sharedPreviewQueue = new TileRequestQueue<Thumbnail>(MAX_PREVIEW_REQUESTS);
