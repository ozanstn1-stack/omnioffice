/**
 * Built-in typed client for the LAN QR wireless presenter remote server.
 */
import { call, callPlain } from "./typed-call";

export interface PresenterStatePayload {
  slideIndex: number;
  totalSlides: number;
  title: string;
  notes: string;
  shade: "none" | "black" | "white";
  elapsedMs: number;
  active: boolean;
}

export interface PresenterRemoteInfo {
  running: boolean;
  url: string | null;
  token: string | null;
  port: number | null;
  qrSvg: string | null;
}

export type PresenterRemoteAction =
  | { action: "next" | "prev" | "blackout" | "whiteout" | "clearShade" | "exit"; slideIndex?: number | null }
  | { action: "goto"; slideIndex: number };

export function startPresenterRemote(state: PresenterStatePayload): Promise<PresenterRemoteInfo> {
  return call((c) => c.presenterRemoteStart(state));
}

export function updatePresenterRemoteState(state: PresenterStatePayload): Promise<void> {
  return call((c) => c.presenterRemoteUpdateState(state)).then(() => undefined);
}

export function stopPresenterRemote(): Promise<void> {
  return call((c) => c.presenterRemoteStop()).then(() => undefined);
}

export function getPresenterRemoteStatus(): Promise<PresenterRemoteInfo> {
  return callPlain((c) => c.presenterRemoteStatus());
}

/** Encodes raw SVG markup as a safe image data URI (never uses dangerouslySetInnerHTML). */
export function svgToDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
