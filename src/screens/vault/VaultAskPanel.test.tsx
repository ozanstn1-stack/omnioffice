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

vi.mock("../../lib/i18n", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/i18n")>();
  return {
    ...actual,
    useT: () => (key: string) => key,
    makeTranslate: () => (key: string) => key,
  };
});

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
    expect(onOpenCitation).toHaveBeenCalledWith("/docs/contract.pdf", 3, "Payment due in 30 days");
  });

  it("supports multi-turn history, collection filter, highlighted citation jump, and Writer report export", async () => {
    const onOpenCitation = vi.fn();
    const onNavigate = vi.fn();
    const onSaveCollections = vi.fn();

    mockAiAskVault
      .mockResolvedValueOnce({
        answer: "Initial term is 12 months [1].",
        usedProvider: "deepseek",
        model: "deepseek-chat",
        retrievalMode: "hybrid",
        citations: [
          {
            documentId: "d1",
            path: "/docs/kira/lease.pdf",
            fileName: "lease.pdf",
            page: 2,
            matchLabel: "page 2",
            snippet: "Initial lease term is twelve months.",
            score: 0.9,
          },
        ],
      })
      .mockResolvedValueOnce({
        answer: "Renewal requires 30 days notice [1].",
        usedProvider: "deepseek",
        model: "deepseek-chat",
        retrievalMode: "hybrid",
        citations: [],
      });

    render(
      <VaultAskPanel
        folderFilter=""
        embeddingConsent={false}
        collections={[{ id: "col-1", name: "Kira", folders: ["/docs/kira"], tags: ["lease"] }]}
        folders={["/docs/kira"]}
        onSaveCollections={onSaveCollections}
        onNavigate={onNavigate}
        onOpenCitation={onOpenCitation}
      />,
    );

    fireEvent.change(screen.getByLabelText("vault.ask.collection"), { target: { value: "col-1" } });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.change(screen.getByPlaceholderText("vault.ask.placeholder"), {
      target: { value: "What is the term?" },
    });
    fireEvent.click(screen.getByRole("button", { name: "vault.ask.submit" }));

    await waitFor(() => expect(screen.getByText("Initial term is 12 months [1].")).toBeInTheDocument());
    expect(mockAiAskVault).toHaveBeenLastCalledWith(expect.objectContaining({ collectionId: "col-1", history: [] }));

    fireEvent.change(screen.getByPlaceholderText("vault.ask.placeholder"), {
      target: { value: "And notice period?" },
    });
    fireEvent.click(screen.getByRole("button", { name: "vault.ask.submit" }));

    await waitFor(() => expect(screen.getByText("Renewal requires 30 days notice [1].")).toBeInTheDocument());
    expect(mockAiAskVault).toHaveBeenLastCalledWith(
      expect.objectContaining({
        collectionId: "col-1",
        history: [
          { role: "user", content: "What is the term?" },
          { role: "assistant", content: "Initial term is 12 months [1]." },
        ],
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: /lease\.pdf/ }));
    expect(onOpenCitation).toHaveBeenCalledWith("/docs/kira/lease.pdf", 2, "Initial lease term is twelve");

    fireEvent.click(screen.getByRole("button", { name: "vault.ask.exportWriter" }));
    expect(onNavigate).toHaveBeenCalledWith("office");
  });
});
