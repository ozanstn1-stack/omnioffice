export interface ParsedLanPairing {
  address: string;
  code: string;
  ip: string;
  port: number;
}

/** Parses an `omnioffice://pair?ip=<ip>&port=<port>&code=<6digits>` URI. */
export function parseLanPairingQr(raw: string): ParsedLanPairing | null {
  try {
    const parsed = new URL(raw.trim());
    if (parsed.protocol !== "omnioffice:" || parsed.hostname !== "pair") return null;
    const ip = parsed.searchParams.get("ip")?.trim() ?? "";
    const portText = parsed.searchParams.get("port")?.trim() ?? "";
    const code = parsed.searchParams.get("code")?.trim() ?? "";
    if (!ip || !/^\d{1,3}(\.\d{1,3}){3}$/.test(ip)) return null;
    if (ip.split(".").some((part) => Number(part) > 255)) return null;
    const port = Number(portText);
    if (!Number.isInteger(port) || port < 1 || port > 65535) return null;
    if (!/^\d{6}$/.test(code)) return null;
    return { address: `${ip}:${port}`, code, ip, port };
  } catch {
    return null;
  }
}
