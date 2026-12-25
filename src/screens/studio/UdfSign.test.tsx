import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { SignaturesPanel } from "./SignaturesPanel";

const { mockUdfSign, mockPickDocumentToken, mockPickSaveToken } = vi.hoisted(() => ({
  mockUdfSign: vi.fn(),
  mockPickDocumentToken: vi.fn(),
  mockPickSaveToken: vi.fn(),
}));

vi.mock("../../lib/api", async () => {
  const actual = await vi.importActual<typeof import("../../lib/api")>("../../lib/api");
  return {
    ...actual,
    udfSign: (payload: unknown) => mockUdfSign(payload),
  };
});

vi.mock("../../lib/file-tokens", async () => {
  const actual = await vi.importActual<typeof import("../../lib/file-tokens")>("../../lib/file-tokens");
  return {
    ...actual,
    pickDocumentToken: (...args: unknown[]) => mockPickDocumentToken(...args),
    pickSaveToken: (...args: unknown[]) => mockPickSaveToken(...args),
  };
});

describe("SignaturesPanel UYAP .udf signing", () => {
  beforeEach(() => {
    mockUdfSign.mockReset().mockResolvedValue({
      output: "C:/docs/dilekce_imzali.udf",
      signature: {
        fieldName: "UYAP sign.sgn",
        subFilter: "UYAP.CAdES",
        digestMatches: true,
        signatureValid: true,
        coversWholeDocument: true,
        modifiedAfterSigning: false,
        supersededByLaterRevision: false,
        signingTime: "2026-12-25T09:00:00Z",
        timestamp: null,
        algorithm: "ECDSA / SHA-256",
        trust: "trusted",
        tsaTrusted: null,
        notes: [],
        signer: {
          subject: "CN=Av. Test",
          issuer: "CN=Test CA",
          serialHex: "01",
          notBefore: "",
          notAfter: "",
          expired: false,
          isCa: false,
          sha256Fingerprint: "aa",
        },
        chain: [],
        chainLinked: true,
        selfSignedChain: false,
        revocation: { state: "unchecked", checkedAt: null, message: null, reason: null },
      },
    });
    mockPickDocumentToken.mockReset().mockResolvedValue({ token: "tok-udf", name: "dilekce.udf", path: "dilekce.udf" });
    mockPickSaveToken
      .mockReset()
      .mockResolvedValue({ token: "tok-out", name: "dilekce_imzali.udf", path: "dilekce_imzali.udf" });
  });

  it("signs a picked UYAP .udf file and renders the verified signer badge", async () => {
    render(
      <SignaturesPanel
        input="tok-pdf"
        windows={false}
        verifying={false}
        archiving={false}
        signing={false}
        ltvReport={null}
        signReport={null}
        certificates={[]}
        certIndex={null}
        setCertIndex={() => undefined}
        pfxPath="tok-pfx"
        setPfxPath={() => undefined}
        pfxName="cert.pfx"
        pfxPassword="secret"
        setPfxPassword={() => undefined}
        shownPage={1}
        setPage={() => undefined}
        reason=""
        setReason={() => undefined}
        location=""
        setLocation={() => undefined}
        signerName=""
        setSignerName={() => undefined}
        appearance={false}
        setAppearance={() => undefined}
        tsaUrl="https://tsa.example"
        setTsaUrl={() => undefined}
        lastResult={null}
        verifySignatures={async () => undefined}
        archiveValidationData={async () => undefined}
        loadCertificates={async () => undefined}
        choosePfx={async () => undefined}
        signDocument={async () => undefined}
      />,
    );

    const btn = await screen.findByTestId("udf-sign-button");
    fireEvent.click(btn);
    await waitFor(() => expect(mockUdfSign).toHaveBeenCalledTimes(1));
    expect(mockUdfSign).toHaveBeenCalledWith({
      input: "tok-udf",
      output: "tok-out",
      pfxPath: "tok-pfx",
      pfxPassword: "secret",
      certIndex: null,
      tsaUrl: "https://tsa.example",
    });
    expect(await screen.findByTestId("udf-sign-result")).toBeTruthy();
  });
});
