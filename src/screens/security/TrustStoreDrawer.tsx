import { useCallback, useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Plus, ShieldCheck, Trash2, X } from "lucide-react";
import { Badge, Button, Card, IconButton, Spinner } from "../../components/ui";
import { useT } from "../../lib/i18n";
import { toAppError } from "../../lib/api";
import { call } from "../../lib/typed-call";

interface TrustedRootItem {
  fingerprint: string;
  subject: string;
  issuer: string;
  notAfter: string;
  source: string;
}

/** Lazy drawer for managing custom root CA certificates (e.g. KamuSM / corporate CA). */
export function TrustStoreDrawer({ onClose, onChanged }: { onClose: () => void; onChanged: () => void }) {
  const t = useT();
  const [roots, setRoots] = useState<TrustedRootItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await call((c) => c.trustStoreList());
      setRoots(list);
    } catch (err) {
      setError(toAppError(err).message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    call((c) => c.trustStoreList())
      .then((list) => {
        if (!cancelled) {
          setRoots(list);
          setError(null);
        }
      })
      .catch((err) => {
        if (!cancelled) setError(toAppError(err).message);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const importRoot = async () => {
    const picked = await openDialog({
      multiple: false,
      title: t("verify.trustStoreAdd"),
      filters: [{ name: "Certificates", extensions: ["cer", "crt", "der", "pem"] }],
    }).catch(() => null);
    if (!picked) return;
    const filePath = String(Array.isArray(picked) ? picked[0] : picked);
    setBusy(true);
    setError(null);
    try {
      await call((c) => c.trustStoreAdd(filePath));
      await load();
      onChanged();
    } catch (err) {
      setError(toAppError(err).message);
    } finally {
      setBusy(false);
    }
  };

  const removeRoot = async (fingerprint: string) => {
    setBusy(true);
    setError(null);
    try {
      await call((c) => c.trustStoreRemove(fingerprint));
      await load();
      onChanged();
    } catch (err) {
      setError(toAppError(err).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card className="p-4 flex flex-col gap-3" data-testid="trust-store-drawer">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <ShieldCheck size={16} style={{ color: "var(--accent)" }} aria-hidden />
          <strong className="text-sm">{t("verify.trustStoreTitle")}</strong>
        </div>
        <div className="flex items-center gap-2">
          <Button
            size="sm"
            variant="primary"
            icon={<Plus size={13} />}
            disabled={busy}
            onClick={() => void importRoot()}
          >
            {t("verify.trustStoreAdd")}
          </Button>
          <IconButton label={t("common.close")} onClick={onClose}>
            <X size={14} />
          </IconButton>
        </div>
      </div>
      <p className="text-xs muted">{t("verify.trustStoreHint")}</p>
      {error ? (
        <p className="text-xs" style={{ color: "var(--danger)" }}>
          {error}
        </p>
      ) : null}
      {loading ? (
        <div className="flex items-center gap-2 text-xs muted">
          <Spinner size={14} /> {t("common.loading")}
        </div>
      ) : roots.length === 0 ? (
        <p className="text-xs muted">{t("verify.trustStoreEmpty")}</p>
      ) : (
        <div className="flex flex-col gap-2">
          {roots.map((root) => (
            <div
              key={root.fingerprint}
              className="flex items-start justify-between gap-3 border-b pb-2 last:border-0"
              style={{ borderColor: "var(--border)" }}
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="text-xs font-medium truncate">{root.subject}</span>
                  <Badge>{root.source}</Badge>
                </div>
                <p className="text-[11px] muted truncate">{root.fingerprint}</p>
              </div>
              <IconButton
                label={t("verify.trustStoreRemove")}
                disabled={busy}
                onClick={() => void removeRoot(root.fingerprint)}
              >
                <Trash2 size={13} />
              </IconButton>
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}
