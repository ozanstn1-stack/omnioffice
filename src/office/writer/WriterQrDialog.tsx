import { useState } from "react";
import { QrCode } from "lucide-react";
import { Button } from "../../components/ui";
import { qrGenerate } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { Dialog } from "../office-ui";

export function WriterQrDialog({
  onInsert,
  onClose,
}: {
  onInsert: (pngBase64: string, payload: string, sizePt: number) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [payload, setPayload] = useState("");
  const [sizePt, setSizePt] = useState(110);
  const [preview, setPreview] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const generate = async () => {
    const trimmed = payload.trim();
    if (!trimmed) return;
    setBusy(true);
    setError("");
    try {
      const result = await qrGenerate(trimmed, 320);
      setPreview(result.pngBase64);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const insert = async () => {
    const trimmed = payload.trim();
    if (!trimmed) return;
    setBusy(true);
    setError("");
    try {
      const png = preview ?? (await qrGenerate(trimmed, 320)).pngBase64;
      onInsert(png, trimmed, sizePt);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const sizeLabel = `${t("writer.qrSize")}: ${sizePt} pt`;

  return (
    <Dialog title={t("writer.qrTitle")} onClose={onClose}>
      <div className="flex flex-col gap-3 min-w-[260px]" data-testid="writer-qr-dialog">
        <div>
          <label className="label" htmlFor="writer-qr-payload">
            {t("writer.qrPayload")}
          </label>
          <textarea
            id="writer-qr-payload"
            className="textarea w-full"
            rows={2}
            value={payload}
            placeholder={t("writer.qrPlaceholder")}
            onChange={(event) => {
              setPayload(event.target.value);
              setPreview(null);
            }}
            data-testid="writer-qr-input"
          />
        </div>
        <div>
          <label className="label" htmlFor="writer-qr-size">
            {sizeLabel}
          </label>
          <input
            id="writer-qr-size"
            type="range"
            min={60}
            max={240}
            step={10}
            value={sizePt}
            onChange={(event) => setSizePt(Number(event.target.value))}
          />
        </div>
        {preview ? (
          <div className="flex justify-center p-2 rounded border border-border/40 bg-white">
            <img src={`data:image/png;base64,${preview}`} alt={t("writer.qrTitle")} width={144} height={144} />
          </div>
        ) : null}
        {error ? (
          <p className="text-xs" style={{ color: "var(--danger)" }} role="alert">
            {error}
          </p>
        ) : null}
        <div className="flex items-center justify-end gap-2">
          <Button size="sm" variant="ghost" disabled={busy || !payload.trim()} onClick={() => void generate()}>
            <QrCode size={14} /> {t("writer.qrPreview")}
          </Button>
          <Button
            size="sm"
            variant="primary"
            disabled={busy || !payload.trim()}
            onClick={() => void insert()}
            data-testid="writer-qr-insert"
          >
            {t("writer.qrInsert")}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
