import { useEffect, useRef, useState } from "react";
import { appCacheDir, join } from "@tauri-apps/api/path";
import { Download, Paperclip, Plus, Trash2 } from "lucide-react";
import { Badge, Button, Card, Field, Spinner, TextInput } from "../../components/ui";
import { pickDocumentToken, pickSaveToken, suggestedOutputPath } from "../../lib/file-tokens";
import { formatBytes } from "../../lib/format";
import { useT } from "../../lib/i18n";
import { isAndroid, pickAndroidFiles, saveFileOnAndroid } from "../../lib/mobile";
import { reportError, useToasts } from "../../lib/store";
import { call } from "../../lib/typed-call";
import type { EmbeddedFileInfo } from "../../lib/generated/specta";

const RELATIONSHIPS = ["Data", "Alternative", "Source", "Supplement", "Unspecified"] as const;

export function PdfAttachmentsPanel({ input, onUpdated }: { input: string | null; onUpdated?: () => void }) {
  const t = useT();
  const tRef = useRef(t);
  const [items, setItems] = useState<EmbeddedFileInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [description, setDescription] = useState("");
  const [relationship, setRelationship] = useState<(typeof RELATIONSHIPS)[number]>("Data");

  useEffect(() => {
    tRef.current = t;
  }, [t]);

  useEffect(() => {
    let cancelled = false;
    void Promise.resolve().then(() => {
      if (cancelled) return;
      if (!input) {
        setItems([]);
        setLoading(false);
        return;
      }
      setLoading(true);
      void call((c) => c.pdfListAttachments(input, null))
        .then((list) => {
          if (!cancelled) setItems(list);
        })
        .catch((err) => {
          if (!cancelled) {
            reportError(err, tRef.current);
            setItems([]);
          }
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    });
    return () => {
      cancelled = true;
    };
  }, [input]);

  const attachFile = async () => {
    if (!input) return;
    setBusy(true);
    try {
      let attachmentPath: string | null = null;
      if (isAndroid()) {
        const picked = await pickAndroidFiles({ multiple: false, accept: "any" }).catch(() => []);
        attachmentPath = picked[0] ?? null;
      } else {
        const picked = await pickDocumentToken().catch(() => null);
        attachmentPath = picked?.token ?? null;
      }
      if (!attachmentPath) return;

      const defaultOut = await suggestedOutputPath(input, "_attached", "attached.pdf");
      let outPath: string | null = null;
      let androidName = "attached.pdf";
      if (isAndroid()) {
        outPath = await join(await appCacheDir(), androidName);
      } else {
        const target = await pickSaveToken(defaultOut, ["pdf"]).catch(() => null);
        if (!target) return;
        outPath = target.token;
        androidName = target.path ?? target.name;
      }
      const next = await call((c) =>
        c.pdfEmbedAttachment(input, attachmentPath!, outPath!, description.trim() || null, relationship),
      );
      if (isAndroid()) {
        await saveFileOnAndroid(outPath, androidName);
      }
      setItems(next);
      setDescription("");
      useToasts.getState().push({ kind: "success", title: t("attachments.attached"), detail: androidName });
      onUpdated?.();
    } catch (err) {
      reportError(err, t);
    } finally {
      setBusy(false);
    }
  };

  const extract = async (name: string) => {
    if (!input) return;
    setBusy(true);
    try {
      if (isAndroid()) {
        const tempPath = await join(await appCacheDir(), name);
        await call((c) => c.pdfExtractAttachment(input, name, tempPath, null));
        const saved = await saveFileOnAndroid(tempPath, name);
        if (saved) useToasts.getState().push({ kind: "success", title: t("attachments.extracted"), detail: saved });
        return;
      }
      const ext = name.includes(".") ? [name.split(".").pop()!] : [];
      const target = await pickSaveToken(name, ext).catch(() => null);
      if (!target) return;
      await call((c) => c.pdfExtractAttachment(input, name, target.token, null));
      useToasts.getState().push({
        kind: "success",
        title: t("attachments.extracted"),
        detail: target.path ?? target.name,
      });
    } catch (err) {
      reportError(err, t);
    } finally {
      setBusy(false);
    }
  };

  const remove = async (name: string) => {
    if (!input) return;
    setBusy(true);
    try {
      const defaultOut = await suggestedOutputPath(input, "_no_attachments", "updated.pdf");
      let outPath: string | null = null;
      let label = "updated.pdf";
      if (isAndroid()) {
        outPath = await join(await appCacheDir(), label);
      } else {
        const target = await pickSaveToken(defaultOut, ["pdf"]).catch(() => null);
        if (!target) return;
        outPath = target.token;
        label = target.path ?? target.name;
      }
      const next = await call((c) => c.pdfRemoveAttachment(input, name, outPath!));
      if (isAndroid()) {
        await saveFileOnAndroid(outPath, label);
      }
      setItems(next);
      useToasts.getState().push({ kind: "success", title: t("attachments.removed"), detail: label });
      onUpdated?.();
    } catch (err) {
      reportError(err, t);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card className="p-4 stack" data-testid="studio-attachments-panel">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <div className="flex items-center gap-2">
          <Paperclip size={16} />
          <strong>{t("studio.attachmentsTab")}</strong>
        </div>
        <span className="muted small">{t("attachments.hint")}</span>
      </div>

      <div className="grid gap-2" style={{ gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))" }}>
        <Field label={t("attachments.description")}>
          <TextInput
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder={t("attachments.descriptionPlaceholder")}
            disabled={busy || !input}
          />
        </Field>
        <Field label={t("attachments.relationship")}>
          <select
            className="input"
            aria-label={t("attachments.relationship")}
            value={relationship}
            onChange={(e) => setRelationship(e.target.value as (typeof RELATIONSHIPS)[number])}
            disabled={busy || !input}
          >
            {RELATIONSHIPS.map((rel) => (
              <option key={rel} value={rel}>
                {rel}
              </option>
            ))}
          </select>
        </Field>
        <div className="flex items-end">
          <Button
            variant="primary"
            icon={<Plus size={14} />}
            disabled={busy || !input}
            onClick={() => void attachFile()}
          >
            {t("attachments.embed")}
          </Button>
        </div>
      </div>

      {loading ? (
        <div className="flex items-center gap-2 text-xs muted">
          <Spinner size={14} /> {t("common.loading")}
        </div>
      ) : items.length === 0 ? (
        <p className="muted small">{t("attachments.empty")}</p>
      ) : (
        <div className="flex flex-col gap-2">
          {items.map((item) => (
            <div
              key={item.name}
              className="card-soft p-3 flex items-center justify-between gap-3 flex-wrap"
              data-testid="attachment-row"
            >
              <div className="flex flex-col gap-1 min-w-0">
                <div className="flex items-center gap-2 flex-wrap">
                  <strong className="text-sm break-all">{item.name}</strong>
                  <Badge>{item.mimeType}</Badge>
                  <Badge tone="accent">{item.relationship}</Badge>
                  <span className="muted text-xs">{formatBytes(item.sizeBytes)}</span>
                </div>
                {item.description ? <span className="muted text-xs">{item.description}</span> : null}
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                <Button
                  size="sm"
                  variant="ghost"
                  icon={<Download size={13} />}
                  disabled={busy}
                  onClick={() => void extract(item.name)}
                >
                  {t("attachments.extract")}
                </Button>
                <Button
                  size="sm"
                  variant="danger"
                  icon={<Trash2 size={13} />}
                  disabled={busy}
                  onClick={() => void remove(item.name)}
                >
                  {t("attachments.remove")}
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}
