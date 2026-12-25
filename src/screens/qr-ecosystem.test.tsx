import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { parseLanPairingQr } from "../lib/lan-qr";
import { WriterQrDialog } from "../office/writer/WriterQrDialog";
import { LanSyncCard } from "./lan-sync-card";

const qrMocks = vi.hoisted(() => ({
  qrGenerate: vi.fn(),
  qrDecodeImage: vi.fn(),
  lanStatus: vi.fn(),
  lanTrashList: vi.fn(),
  lanPair: vi.fn(),
}));

vi.mock("../lib/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/api")>()),
  qrGenerate: (payload: string, sizePx?: number) => qrMocks.qrGenerate(payload, sizePx),
  qrDecodeImage: (b64: string) => qrMocks.qrDecodeImage(b64),
}));

vi.mock("../lib/lan-sync", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/lan-sync")>()),
  lanStatus: () => qrMocks.lanStatus(),
  lanTrashList: () => qrMocks.lanTrashList(),
  lanPair: (address: string, code: string) => qrMocks.lanPair(address, code),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => undefined),
}));

describe("QR ecosystem", () => {
  beforeEach(() => {
    qrMocks.qrGenerate.mockResolvedValue({ pngBase64: "iVBORw0KGgo=", svg: "<svg></svg>" });
    qrMocks.qrDecodeImage.mockResolvedValue("omnioffice://pair?ip=192.168.1.25&port=49152&code=654321");
    qrMocks.lanTrashList.mockResolvedValue([]);
    qrMocks.lanPair.mockResolvedValue({
      identity: { deviceId: "d1", name: "Host", fingerprint: "abcdef1234567890" },
      encrypted: true,
      host: null,
      peers: [],
    });
    qrMocks.lanStatus.mockResolvedValue({
      identity: { deviceId: "d1", name: "MyPC", fingerprint: "abcdef1234567890" },
      encrypted: true,
      host: {
        port: 49152,
        folder: "/shared",
        code: "123456",
        expiresInSecs: 120,
        attemptsLeft: 5,
        hostIp: "192.168.1.25",
        pairingQrPayload: "omnioffice://pair?ip=192.168.1.25&port=49152&code=123456",
      },
      peers: [],
    });
  });

  it("parses valid omnioffice://pair URIs and rejects invalid ones", () => {
    expect(parseLanPairingQr("omnioffice://pair?ip=192.168.1.25&port=49152&code=123456")).toEqual({
      address: "192.168.1.25:49152",
      code: "123456",
      ip: "192.168.1.25",
      port: 49152,
    });
    expect(parseLanPairingQr("https://example.com?ip=192.168.1.25&port=49152&code=123456")).toBeNull();
    expect(parseLanPairingQr("omnioffice://pair?ip=999.1.1.1&port=49152&code=123456")).toBeNull();
    expect(parseLanPairingQr("omnioffice://pair?ip=192.168.1.25&port=49152&code=12ab")).toBeNull();
  });

  it("displays host pairing QR and pairs from pasted QR URI", async () => {
    render(<LanSyncCard />);
    const showBtn = await screen.findByTestId("lan-show-qr");
    fireEvent.click(showBtn);
    await waitFor(() => {
      expect(qrMocks.qrGenerate).toHaveBeenCalledWith("omnioffice://pair?ip=192.168.1.25&port=49152&code=123456", 220);
      expect(screen.getByTestId("lan-host-qr-img")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("lan-pair-qr"));
    fireEvent.change(screen.getByTestId("lan-pair-qr-input"), {
      target: { value: "omnioffice://pair?ip=192.168.1.25&port=49152&code=123456" },
    });
    fireEvent.click(screen.getByTestId("lan-pair-qr-submit"));
    await waitFor(() => {
      expect(qrMocks.lanPair).toHaveBeenCalledWith("192.168.1.25:49152", "123456");
    });
  });

  it("inserts a generated QR code image from WriterQrDialog", async () => {
    const onInsert = vi.fn();
    const onClose = vi.fn();
    render(<WriterQrDialog onInsert={onInsert} onClose={onClose} />);
    fireEvent.change(screen.getByTestId("writer-qr-input"), {
      target: { value: "https://omnioffice.local/doc/1" },
    });
    fireEvent.click(screen.getByTestId("writer-qr-insert"));
    await waitFor(() => {
      expect(qrMocks.qrGenerate).toHaveBeenCalledWith("https://omnioffice.local/doc/1", 320);
      expect(onInsert).toHaveBeenCalledWith("iVBORw0KGgo=", "https://omnioffice.local/doc/1", 110);
      expect(onClose).toHaveBeenCalled();
    });
  });
});
