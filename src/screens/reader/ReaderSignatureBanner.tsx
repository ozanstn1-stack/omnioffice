/** Lazy thin verification banner shown in Reader when a PDF carries digital signatures. */
import { useEffect, useState } from "react";
import { ShieldAlert, ShieldCheck, ShieldQuestion } from "lucide-react";
import { pdfVerifySignatures } from "../../lib/api";
import { useT } from "../../lib/i18n";
import type { Navigate } from "../../lib/nav";

type BannerState =
  | { kind: "none" }
  | { kind: "valid"; count: number }
  | { kind: "invalid"; count: number }
  | { kind: "unverified"; count: number };

function classify(report: Awaited<ReturnType<typeof pdfVerifySignatures>>): BannerState {
  const sigs = report.signatures ?? [];
  if (sigs.length === 0) return { kind: "none" };
  const hasInvalid = sigs.some((sig) => Boolean(sig.modifiedAfterSigning) || !sig.digestMatches);
  if (hasInvalid) return { kind: "invalid", count: sigs.length };
  const allVerified = sigs.every(
    (sig) => !sig.modifiedAfterSigning && Boolean(sig.digestMatches) && sig.trust === "trusted",
  );
  if (allVerified) return { kind: "valid", count: sigs.length };
  return { kind: "unverified", count: sigs.length };
}

export function ReaderSignatureBanner({ path, onNavigate }: { path: string; onNavigate?: Navigate }) {
  const t = useT();
  const [result, setResult] = useState<{ path: string; state: BannerState }>({ path: "", state: { kind: "none" } });

  useEffect(() => {
    let active = true;
    if (!path) return;
    pdfVerifySignatures(path)
      .then((report) => {
        if (active) setResult({ path, state: classify(report) });
      })
      .catch(() => {
        if (active) setResult({ path, state: { kind: "none" } });
      });
    return () => {
      active = false;
    };
  }, [path]);

  const state: BannerState = result.path === path ? result.state : { kind: "none" };
  if (state.kind === "none") return null;

  const isValid = state.kind === "valid";
  const isInvalid = state.kind === "invalid";
  const Icon = isValid ? ShieldCheck : isInvalid ? ShieldAlert : ShieldQuestion;
  const color = isValid ? "var(--ok)" : isInvalid ? "var(--danger)" : "var(--warning, #d97706)";
  const label = isValid
    ? t("reader.sigBannerValid", { count: state.count })
    : isInvalid
      ? t("reader.sigBannerInvalid", { count: state.count })
      : t("reader.sigBannerUnverified", { count: state.count });

  return (
    <div
      role="status"
      className="flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 text-xs border-b shrink-0"
      style={{ borderColor: "var(--border)", background: "var(--bg-soft)" }}
    >
      <span className="flex items-center gap-1.5 font-medium" style={{ color }}>
        <Icon size={14} />
        {label}
      </span>
      {onNavigate ? (
        <button type="button" className="btn btn-sm btn-soft" onClick={() => onNavigate("verify", { files: [path] })}>
          {t("reader.sigBannerInspect")}
        </button>
      ) : null}
    </div>
  );
}
