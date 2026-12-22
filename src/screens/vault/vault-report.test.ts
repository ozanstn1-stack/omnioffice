import { describe, expect, it } from "vitest";
import { formatVaultConversationMarkdown, pickCitationQuery } from "./vault-report";

describe("vault-report helpers", () => {
  it("extracts clean search phrase from citation snippet", () => {
    expect(pickCitationQuery("…Payment due in 30 days, subject to VAT.")).toBe("Payment due in 30 days");
    expect(pickCitationQuery("<vault_excerpt>Kira sözleşmesi 1 yıllıktır.</vault_excerpt>")).toBe(
      "Kira sözleşmesi 1 yıllıktır",
    );
    expect(pickCitationQuery("   …  ")).toBe("");
  });

  it("formats multi-turn conversation and citations as Writer Markdown", () => {
    const md = formatVaultConversationMarkdown(
      [
        {
          question: "Ödeme vadesi nedir?",
          answer: "Ödeme 30 gün içinde yapılır [1].",
          citations: [
            {
              documentId: "d1",
              path: "/docs/sozlesme.pdf",
              fileName: "sozlesme.pdf",
              page: 4,
              matchLabel: "page 4",
              snippet: "Ödeme süresi fatura tarihinden itibaren 30 gündür.",
              score: 0.94,
            },
          ],
        },
      ],
      "Sözleşmeler",
    );
    expect(md).toContain("# Vault Research Report — Sözleşmeler");
    expect(md).toContain("## 1. Ödeme vadesi nedir?");
    expect(md).toContain("Ödeme 30 gün içinde yapılır [1].");
    expect(md).toContain('- [1] **sozlesme.pdf** (p. 4): "Ödeme süresi fatura tarihinden itibaren 30 gündür."');
  });
});
