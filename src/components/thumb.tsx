import { useEffect, useRef, useState } from "react";
import { pageThumbnail } from "../lib/api";
import { Spinner } from "./ui";
import { useT } from "../lib/i18n";
import { getCachedThumb, peekCachedThumb, rememberThumb, sharedThumbQueue, thumbCacheKey } from "../lib/thumb-cache";
import type { TileRequest } from "../lib/tiles";
import type { Thumbnail } from "../lib/types";

export function Thumb({
  path,
  page,
  size,
  password,
  refreshedAt,
}: {
  path: string;
  page: number;
  size: number;
  password?: string;
  refreshedAt: number;
}) {
  const t = useT();
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const requested = useRef(false);
  const identity = `${path}:${page}:${refreshedAt}`;
  const [lastIdentity, setLastIdentity] = useState(identity);
  if (lastIdentity !== identity) {
    setLastIdentity(identity);
    setSrc(null);
    setFailed(false);
  }
  const cacheKey = thumbCacheKey(path, page, size, refreshedAt);
  const cached = peekCachedThumb(cacheKey) ?? null;
  const shown = src ?? cached;

  useEffect(() => {
    if (cached !== null) {
      getCachedThumb(cacheKey);
      return;
    }
    const element = containerRef.current;
    if (!element || requested.current) return;
    let cancelled = false;
    let activeRequest: TileRequest<Thumbnail> | null = null;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting) && !requested.current) {
          requested.current = true;
          activeRequest = sharedThumbQueue.request(cacheKey, () => pageThumbnail(path, page, size, password));
          void activeRequest.promise.then(
            (thumb) => {
              if (cancelled) return;
              rememberThumb(cacheKey, thumb.dataUrl);
              setSrc(thumb.dataUrl);
            },
            () => {
              if (!cancelled) setFailed(true);
            },
          );
        }
      },
      { rootMargin: "320px" },
    );
    observer.observe(element);
    return () => {
      cancelled = true;
      activeRequest?.cancel();
      observer.disconnect();
      requested.current = false;
    };
  }, [path, page, size, password, cacheKey, cached]);

  return (
    <div
      ref={containerRef}
      className="w-full h-full flex items-center justify-center overflow-hidden"
      style={{ background: "var(--surface-2)" }}
    >
      {shown ? (
        <img
          src={shown}
          alt={t("common.pageAlt", { page })}
          className="w-full h-full object-contain"
          draggable={false}
        />
      ) : failed ? (
        <span className="text-xs muted">—</span>
      ) : (
        <Spinner size={18} />
      )}
    </div>
  );
}
