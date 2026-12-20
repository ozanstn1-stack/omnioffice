import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { listen } from "@tauri-apps/api/event";
import { VaultAskPanel } from "./VaultAskPanel";

const mockAiAskVault = vi.fn();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(),
}));

vi.mock("../../lib/typed-call", () => ({
  call: (fn: (commands: { aiAskVault: typeof mockAiAskVault }) => unknown) => fn({ aiAskVault: mockAiAskVault }),
}));

vi.mock("../../lib/api", () => ({
  cancelJob: vi.fn().mockResolvedValue(undefined),
  toAppError: (err: unknown) => ({ code: "error", message: String(err) }),
}));

vi.mock("../../lib/i18n", () => ({
  useT: () => (key: string) => key,
}));

describe("VaultAskPanel", () => {
  beforeEach(() => {
    mockAiAskVault.mockReset();
    vi.mocked(listen).mockResolvedValue(() => undefined);
  });

  it("requires consent, sends question, renders answer and clickable citations", async () => {
    const onOpenCitation = vi.fn();
    mockAiAskVault.mockResolvedValue({
      answer: "Payment is due within 30 days [1].",
      usedProvider: "deepseek",
      model: "deepseek-chat",
      retrievalMode: "hybrid",
      citations: [
        {
          documentId: "doc1",
          path: "/docs/contract.pdf",
          fileName: "contract.pdf",
          page: 3,
          matchLabel: "page 3",
          snippet: "Payment due in 30 days.",
          score: 0.91,
        },
      ],
    });

    render(<VaultAskPanel folderFilter="/docs" embeddingConsent={false} onOpenCitation={onOpenCitation} />);

    const submit = screen.getByRole("button", { name: "vault.ask.submit" });
    expect(submit).toBeDisabled();

    fireEvent.change(screen.getByPlaceholderText("vault.ask.placeholder"), {
      target: { value: "When is payment due?" },
    });
    expect(submit).toBeDisabled();

    fireEvent.click(screen.getByRole("checkbox"));
    expect(submit).not.toBeDisabled();

    fireEvent.click(submit);

    await waitFor(() => {
      expect(screen.getByTestId("vault-ask-answer")).toHaveTextContent("Payment is due within 30 days [1].");
    });
    expect(mockAiAskVault).toHaveBeenCalledWith(
      expect.objectContaining({
        question: "When is payment due?",
        folderFilter: "/docs",
        consent: true,
        embeddingConsent: false,
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: /contract\.pdf/ }));
    expect(onOpenCitation).toHaveBeenCalledWith("/docs/contract.pdf", 3);
  });
});
