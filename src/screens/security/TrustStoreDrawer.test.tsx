import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { open } from "@tauri-apps/plugin-dialog";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TrustStoreDrawer } from "./TrustStoreDrawer";

const mockList = vi.fn();
const mockAdd = vi.fn();
const mockRemove = vi.fn();

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

vi.mock("../../lib/typed-call", () => ({
  call: (
    fn: (c: {
      trustStoreList: typeof mockList;
      trustStoreAdd: typeof mockAdd;
      trustStoreRemove: typeof mockRemove;
    }) => unknown,
  ) => fn({ trustStoreList: mockList, trustStoreAdd: mockAdd, trustStoreRemove: mockRemove }),
}));

vi.mock("../../lib/api", () => ({
  toAppError: (err: unknown) => ({ code: "error", message: String(err) }),
}));

vi.mock("../../lib/i18n", () => ({
  useT: () => (key: string) => key,
}));

describe("TrustStoreDrawer", () => {
  beforeEach(() => {
    mockList.mockReset();
    mockAdd.mockReset();
    mockRemove.mockReset();
    vi.mocked(open).mockResolvedValue("/certs/kamusm.cer");
  });

  it("lists, imports, and removes custom root CAs", async () => {
    const onChanged = vi.fn();
    mockList.mockResolvedValue([
      {
        fingerprint: "AA:BB:CC",
        subject: "CN=KamuSM Root",
        issuer: "CN=KamuSM Root",
        notAfter: "2030-01-01",
        source: "custom",
      },
    ]);
    mockAdd.mockResolvedValue({});
    mockRemove.mockResolvedValue(true);

    render(<TrustStoreDrawer onClose={() => undefined} onChanged={onChanged} />);

    await waitFor(() => {
      expect(screen.getByText("CN=KamuSM Root")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "verify.trustStoreAdd" }));
    await waitFor(() => {
      expect(mockAdd).toHaveBeenCalledWith("/certs/kamusm.cer");
      expect(onChanged).toHaveBeenCalledTimes(1);
    });

    fireEvent.click(screen.getByRole("button", { name: "verify.trustStoreRemove" }));
    await waitFor(() => {
      expect(mockRemove).toHaveBeenCalledWith("AA:BB:CC");
      expect(onChanged).toHaveBeenCalledTimes(2);
    });
  });
});
