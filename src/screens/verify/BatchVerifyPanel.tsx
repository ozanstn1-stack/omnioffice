import { useMemo, useState } from "react";
import { Copy, Download, FolderOpen, ShieldCheck } from "lucide-react";
import { Badge, Button, Card, Spinner } from "../../components/ui";
import { pickDocumentTokens } from "../../lib/file-tokens";
import { isAndroid, pickAndroidFilesWithMime } from "../../lib/mobile";
import { useT } from "../../lib/i18n";
import { reportError, useToasts } from "../../lib/store";
import { pdfVerifyBatch, toAppError, type BatchVerifyEntry } from "../../lib/api";

function csvEscape(value: string): string {
  return /[",\n\r]/.test(value) ? `"${value.replace(/"/g, '""')}"` : value;
}

export function formatBatchCsv(entries: BatchVerifyEntry[]): string {
  const rows = [
    "fileName,format,verdict,signatureCount,validCount,trustedCount,signerSummary,error",
    ...entries.map((e) =>
      [
        csvEscape(e.fileName),
        csvEscape(e.format),
        csvEscape(e.verdict),
        String(e.signatureCount),
        String(e.validCount),
        String(e.trustedCount),
        csvEscape(e.signerSummary),
        csvEscape(e.error ?? ""),
      ].join(","),
    ),
  ];
  return `${rows.join("\n")}\n`;
}

export function formatBatchMarkdown(entries: BatchVerifyEntry[]): string {
  const esc = (s: string) =>
    s
      .replace(/\\/g, "\\\\")
      .replace(/\|/g, "\\|")
      .replace(/[\r\n]/g, " ");
  const header =
    "| File | Format | Verdict | Signatures | Valid | Trusted | Signer | Error |\n" +
    "| --- | --- | --- | ---: | ---: | ---: | --- | --- |";
  const rows = entries.map(
    (e) =>
      `| ${esc(e.fileName)} | ${esc(e.format)} | ${esc(e.verdict)} | ${e.signatureCount} | ${e.validCount} | ${e.trustedCount} | ${esc(e.signerSummary)} | ${esc(e.error ?? "")} |`,
  );
  return [header, ...rows].join("\n") + "\n";
}

function verdictTone(verdict: string): "ok" | "warn" | "danger" | "accent" {
  if (verdict === "valid") return "ok";
  if (verdict === "invalid" || verdict === "modified") return "danger";
  if (verdict === "unreadable") return "warn";
  return "accent";
}

export function BatchVerifyPanel({ onClose }: { onClose?: () => void }) {
  const t = useT();
  const pushToast = useToasts((s) => s.push);
  const [entries, setEntries] = useState<BatchVerifyEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [filter, setFilter] = useState<string>("all");
  const [error, setError] = useState<string | null>(null);

  const counts = useMemo(() => {
    const out = { valid: 0, modified: 0, invalid: 0, unsigned: 0, unreadable: 0 };
    for (const entry of entries) {
      if (entry.verdict in out) out[entry.verdict as keyof typeof out] += 1;
    }
    return out;
  }, [entries]);

  const visible = useMemo(
    () => (filter === "all" ? entries : entries.filter((e) => e.verdict === filter)),
    [entries, filter],
  );

  const pickAndRun = async () => {
    setError(null);
    let paths: string[] = [];
    if (isAndroid()) {
      paths = await pickAndroidFilesWithMime(["application/pdf", "application/zip", "*/*"], true).catch(() => []);
    } else {
      const picked = await pickDocumentTokens(["pdf", "udf"], true).catch(() => []);
      paths = picked.map((p) => p.token);
    }
    if (!paths.length) return;
    setBusy(true);
    try {
      const results = await pdfVerifyBatch(paths);
      setEntries(results);
      pushToast({ kind: "success", title: t("verify.batchDone", { count: results.length }) });
    } catch (caught) {
      setError(toAppError(caught).message);
      reportError(caught, t);
    } finally {
      setBusy(false);
    }
  };

  const exportReport = async (kind: "csv" | "md") => {
    if (!entries.length) return;
    const text = kind === "csv" ? formatBatchCsv(entries) : formatBatchMarkdown(entries);
    const mime = kind === "csv" ? "text/csv;charset=utf-8" : "text/markdown;charset=utf-8";
    try {
      if (typeof URL !== "undefined" && typeof URL.createObjectURL === "function") {
        const url = URL.createObjectURL(new Blob([text], { type: mime }));
        const link = document.createElement("a");
        link.href = url;
        link.download = `signature-audit.${kind}`;
        document.body.appendChild(link);
        link.click();
        link.remove();
        URL.revokeObjectURL(url);
        pushToast({ kind: "success", title: t("verify.batchExported"), detail: `signature-audit.${kind}` });
        return;
      }
    } catch {
      // Fall through to clipboard
    }
    try {
      await navigator.clipboard?.writeText(text);
      pushToast({ kind: "success", title: t("verify.batchCopied") });
    } catch (caught) {
      reportError(caught, t);
    }
  };

  return (
    <Card className="stack" data-testid="batch-verify-panel">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <div className="flex items-center gap-2">
          <ShieldCheck size={16} />
          <strong>{t("verify.batchTitle")}</strong>
        </div>
        <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
          <Button
            size="sm"
            variant="primary"
            icon={<FolderOpen size={14} />}
            disabled={busy}
            onClick={() => void pickAndRun()}
          >
            {t("verify.batchPick")}
          </Button>
          {entries.length ? (
            <>
              <Button size="sm" variant="ghost" icon={<Download size={14} />} onClick={() => void exportReport("csv")}>
                {t("verify.batchExportCsv")}
              </Button>
              <Button size="sm" variant="ghost" icon={<Copy size={14} />} onClick={() => void exportReport("md")}>
                {t("verify.batchExportMd")}
              </Button>
            </>
          ) : null}
          {onClose ? (
            <Button size="sm" variant="ghost" onClick={onClose}>
              {t("common.close")}
            </Button>
          ) : null}
        </div>
      </div>
      <p className="muted small">{t("verify.batchHint")}</p>
      {busy ? (
        <div className="row">
          <Spinner size={14} /> <span className="muted small">{t("verify.checking")}</span>
        </div>
      ) : null}
      {error ? (
        <p className="small" style={{ color: "var(--danger)" }}>
          {error}
        </p>
      ) : null}
      {entries.length ? (
        <>
          <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
            {(["all", "valid", "modified", "invalid", "unsigned", "unreadable"] as const).map((key) => {
              const count = key === "all" ? entries.length : counts[key];
              return (
                <button
                  key={key}
                  type="button"
                  className={filter === key ? "btn btn-primary btn-sm" : "btn btn-soft btn-sm"}
                  onClick={() => setFilter(key)}
                >
                  {t(`verify.batchFilter.${key}`)} ({count})
                </button>
              );
            })}
          </div>
          <div style={{ overflowX: "auto", maxHeight: 320, overflowY: "auto" }}>
            <table className="w-full text-xs" style={{ borderCollapse: "collapse" }}>
              <thead>
                <tr style={{ borderBottom: "1px solid var(--border)", textAlign: "left" }}>
                  <th style={{ padding: "6px 8px" }}>{t("verify.batchColFile")}</th>
                  <th style={{ padding: "6px 8px" }}>{t("verify.batchColFormat")}</th>
                  <th style={{ padding: "6px 8px" }}>{t("verify.batchColVerdict")}</th>
                  <th style={{ padding: "6px 8px" }}>{t("verify.batchColSigs")}</th>
                  <th style={{ padding: "6px 8px" }}>{t("verify.batchColSigner")}</th>
                </tr>
              </thead>
              <tbody>
                {visible.map((entry, idx) => (
                  <tr key={`${entry.path}-${idx}`} style={{ borderBottom: "1px solid var(--border)" }}>
                    <td style={{ padding: "6px 8px" }}>{entry.fileName}</td>
                    <td style={{ padding: "6px 8px" }}>{entry.format.toUpperCase()}</td>
                    <td style={{ padding: "6px 8px" }}>
                      <Badge tone={verdictTone(entry.verdict)}>{t(`verify.verdictLabel.${entry.verdict}`)}</Badge>
                    </td>
                    <td style={{ padding: "6px 8px" }}>
                      {entry.validCount}/{entry.signatureCount}
                    </td>
                    <td style={{ padding: "6px 8px" }}>{entry.error ?? (entry.signerSummary || "—")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      ) : null}
    </Card>
  );
}
