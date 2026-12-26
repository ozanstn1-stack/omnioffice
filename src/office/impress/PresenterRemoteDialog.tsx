/**
 * Lazy dialog displaying the LAN QR wireless presenter remote link, token,
 * status, and disconnect control. Renders the QR via an <img> data URI.
 */
import { useEffect, useState } from "react";
import { Copy, Check, Smartphone, Square, X } from "lucide-react";
import { useT } from "../../lib/i18n";
import {
  getPresenterRemoteStatus,
  startPresenterRemote,
  stopPresenterRemote,
  svgToDataUrl,
  type PresenterRemoteInfo,
  type PresenterStatePayload,
} from "../../lib/presenter-remote";
import { reportError } from "../../lib/store";

export function PresenterRemoteDialog({
  initialState,
  onStatusChange,
  onClose,
}: {
  initialState: PresenterStatePayload;
  onStatusChange?: (running: boolean) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [info, setInfo] = useState<PresenterRemoteInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let active = true;
    void getPresenterRemoteStatus()
      .then((current) => {
        if (!active) return;
        setInfo(current);
        onStatusChange?.(current.running);
      })
      .catch(() => {
        if (!active) return;
        setInfo({ running: false, url: null, token: null, port: null, qrSvg: null });
      });
    return () => {
      active = false;
    };
  }, [onStatusChange]);

  const handleStart = async () => {
    setBusy(true);
    try {
      const started = await startPresenterRemote(initialState);
      setInfo(started);
      onStatusChange?.(started.running);
    } catch (err) {
      reportError(err, t);
    } finally {
      setBusy(false);
    }
  };

  const handleStop = async () => {
    setBusy(true);
    try {
      await stopPresenterRemote();
      setInfo({ running: false, url: null, token: null, port: null, qrSvg: null });
      onStatusChange?.(false);
    } catch (err) {
      reportError(err, t);
    } finally {
      setBusy(false);
    }
  };

  const handleCopy = async () => {
    if (!info?.url) return;
    try {
      await navigator.clipboard?.writeText(info.url);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard may be unavailable in restricted webviews.
    }
  };

  const running = Boolean(info?.running);

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={t("impress.remoteTitle")}>
      <div className="modal-card" style={{ maxWidth: 420 }}>
        <div className="row" style={{ alignItems: "center", justifyContent: "space-between", marginBottom: 8 }}>
          <div className="row" style={{ alignItems: "center", gap: 8 }}>
            <Smartphone size={18} />
            <strong>{t("impress.remoteTitle")}</strong>
          </div>
          <button type="button" className="btn btn-soft" aria-label={t("common.close")} onClick={onClose}>
            <X size={14} />
          </button>
        </div>
        <p className="muted small" style={{ marginBottom: 12 }}>
          {t("impress.remoteHint")}
        </p>

        {running && info?.qrSvg && info.url ? (
          <div className="stack" style={{ alignItems: "center", gap: 10 }}>
            <img
              src={svgToDataUrl(info.qrSvg)}
              alt={t("impress.remoteQrAlt")}
              width={180}
              height={180}
              style={{ borderRadius: 8, background: "#ffffff", padding: 8 }}
            />
            <div className="row" style={{ width: "100%", gap: 6, alignItems: "center" }}>
              <input
                type="text"
                readOnly
                value={info.url}
                aria-label={t("impress.remoteUrlLabel")}
                className="input"
                style={{ flex: 1, fontSize: 12 }}
              />
              <button type="button" className="btn btn-soft" onClick={() => void handleCopy()}>
                {copied ? <Check size={14} /> : <Copy size={14} />}
                {copied ? t("common.copied") : t("common.copy")}
              </button>
            </div>
            <p className="muted small" style={{ textAlign: "center" }}>
              {t("impress.remoteSecurityNote")}
            </p>
            <button
              type="button"
              className="btn btn-soft"
              onClick={() => void handleStop()}
              disabled={busy}
              style={{ width: "100%" }}
            >
              <Square size={14} /> {t("impress.remoteStop")}
            </button>
          </div>
        ) : (
          <div className="stack" style={{ gap: 10 }}>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => void handleStart()}
              disabled={busy}
              style={{ width: "100%" }}
            >
              <Smartphone size={14} /> {t("impress.remoteStart")}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
