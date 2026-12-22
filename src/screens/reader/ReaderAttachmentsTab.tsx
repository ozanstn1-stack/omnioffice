import { useEffect, useState } from "react";
import { appCacheDir, join } from "@tauri-apps/api/path";
import { Download, Paperclip } from "lucide-react";
import { Badge, Button, Spinner } from "../../components/ui";
import { pickSaveToken } from "../../lib/file-tokens";
import { formatBytes } from "../../lib/format";
import { useT } from "../../lib/i18n";
import { isAndroid, saveFileOnAndroid } from "../../lib/mobile";
import { reportError, useToasts } from "../../lib/store";
import { call } from "../../lib/typed-call";
import type { EmbeddedFileInfo } from "../../lib/generated/specta";

export function ReaderAttachmentsTab({ path, password }: { path: string; password?: string }) {
  const t = useT();
  const [items, setItems] = useState<EmbeddedFileInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [extracting, setExtracting] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void Promise.resolve().then(() => {
      if (!cancelled) setLoading(true);
    });
    void call((c) => c.pdfListAttachments(path, password ?? null))
      .then((list) => {
        if (!cancelled) setItems(list);
      })
      .catch(() => {
        if (!cancelled) setItems([]);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [path, password]);

  const extract = async (name: string) => {
    setExtracting(name);
    try {
      if (isAndroid()) {
        const tempPath = await join(await appCacheDir(), name);
        await call((c) => c.pdfExtractAttachment(path, name, tempPath, password ?? null));
        const saved = await saveFileOnAndroid(tempPath, name);
        if (saved) useToasts.getState().push({ kind: "success", title: t("attachments.extracted"), detail: saved });
        return;
      }
      const ext = name.includes(".") ? [name.split(".").pop()!] : [];
      const target = await pickSaveToken(name, ext).catch(() => null);
      if (!target) return;
      await call((c) => c.pdfExtractAttachment(path, name, target.token, password ?? null));
      useToasts.getState().push({
        kind: "success",
        title: t("attachments.extracted"),
        detail: target.path ?? target.name,
      });
    } catch (err) {
      reportError(err, t);
    } finally {
      setExtracting(null);
    }
  };

  if (loading) {
    return (
      <div className="flex items-center gap-2 text-xs muted py-3">
        <Spinner size={14} /> {t("common.loading")}
      </div>
    );
  }

  if (items.length === 0) {
    return (
      <div className="flex flex-col items-center gap-2 py-6 text-center muted text-xs">
        <Paperclip size={18} aria-hidden />
        <span>{t("attachments.empty")}</span>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2" data-testid="reader-attachments-tab">
      {items.map((item) => (
        <div key={item.name} className="card-soft p-2.5 flex flex-col gap-1.5" style={{ borderColor: "var(--border)" }}>
          <div className="flex items-start justify-between gap-2">
            <span className="text-xs font-medium break-all">{item.name}</span>
            <Button
              size="sm"
              variant="ghost"
              icon={<Download size={12} />}
              disabled={extracting === item.name}
              onClick={() => void extract(item.name)}
            >
              {t("attachments.extract")}
            </Button>
          </div>
          <div className="flex flex-wrap items-center gap-1">
            <Badge>{item.mimeType}</Badge>
            <Badge tone="accent">{item.relationship}</Badge>
            <span className="text-[11px] muted">{formatBytes(item.sizeBytes)}</span>
          </div>
          {item.description ? <p className="text-[11px] muted">{item.description}</p> : null}
        </div>
      ))}
    </div>
  );
}
