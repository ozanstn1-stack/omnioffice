import { useState } from "react";
import { appCacheDir, join } from "@tauri-apps/api/path";
import { CheckCircle2, FilePenLine, RotateCcw, Save } from "lucide-react";
import { Badge, Button } from "../../components/ui";
import { pickSaveToken, suggestedOutputPath } from "../../lib/file-tokens";
import type {
  FieldIssue_Serialize,
  FieldValue_Deserialize,
  PdfFormFieldInfo_Serialize,
} from "../../lib/generated/specta";
import { useT } from "../../lib/i18n";
import { isAndroid, saveFileOnAndroid } from "../../lib/mobile";
import { reportError, useToasts } from "../../lib/store";
import { call } from "../../lib/typed-call";
import { isFillableField } from "./ReaderFormOverlay";

function toWireValues(
  fields: readonly PdfFormFieldInfo_Serialize[],
  values: Readonly<Record<string, string>>,
): FieldValue_Deserialize[] {
  return fields
    .filter(isFillableField)
    .filter((field) => Object.prototype.hasOwnProperty.call(values, field.name))
    .map((field) => ({ name: field.name, value: values[field.name] ?? "" }));
}

export function ReaderFormBar({
  path,
  password,
  fields,
  values,
  issues,
  active,
  onToggleActive,
  onIssues,
  onReset,
}: {
  path: string;
  password?: string;
  fields: readonly PdfFormFieldInfo_Serialize[];
  values: Readonly<Record<string, string>>;
  issues: readonly FieldIssue_Serialize[];
  active: boolean;
  onToggleActive: () => void;
  onIssues: (next: FieldIssue_Serialize[]) => void;
  onReset: () => void;
}) {
  const t = useT();
  const pushToast = useToasts((s) => s.push);
  const [busy, setBusy] = useState(false);

  const fillable = fields.filter(isFillableField);
  if (fillable.length === 0) return null;

  const filledCount = fillable.filter((field) => {
    const current = values[field.name] ?? field.value ?? "";
    return current.trim() !== "" && current.trim().toLowerCase() !== "off";
  }).length;
  const errorCount = issues.filter((issue) => issue.severity === "error").length;

  const validate = async () => {
    setBusy(true);
    try {
      const result = await call((c) => c.pdfValidateForm(path, toWireValues(fields, values), password ?? null));
      onIssues(result);
      if (result.length === 0) {
        pushToast({ kind: "success", title: t("reader.formValid") });
      } else {
        pushToast({
          kind: "info",
          title: t.plural("reader.formIssues", result.length, { count: result.length }),
        });
      }
    } catch (err) {
      reportError(err, t);
    } finally {
      setBusy(false);
    }
  };

  const saveFilled = async () => {
    setBusy(true);
    try {
      const wireValues = toWireValues(fields, values);
      const defaultOut = await suggestedOutputPath(path, "_filled", "filled.pdf");
      let outPath: string | null = null;
      let label = "filled.pdf";
      if (isAndroid()) {
        outPath = await join(await appCacheDir(), label);
      } else {
        const target = await pickSaveToken(defaultOut, ["pdf"]).catch(() => null);
        if (!target) return;
        outPath = target.token;
        label = target.path ?? target.name;
      }
      const report = await call((c) =>
        c.pdfFillForm({
          input: path,
          output: { path: outPath!, overwrite: "unique_name" },
          values: wireValues,
          password: password ?? null,
        }),
      );
      if (isAndroid()) {
        await saveFileOnAndroid(outPath, label);
      }
      const detail = report.warnings?.length ? `${label} — ${report.warnings[0]}` : label;
      pushToast({ kind: "success", title: t("reader.formSaved"), detail });
    } catch (err) {
      reportError(err, t);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="px-4 py-1.5 text-xs shrink-0 flex items-center gap-2 flex-wrap border-b"
      style={{ background: "var(--surface-2)", borderColor: "var(--border)" }}
      data-testid="reader-form-bar"
    >
      <FilePenLine size={14} aria-hidden />
      <span className="font-medium">{t("reader.formDetected", { count: fillable.length })}</span>
      <Badge>{t("reader.formProgress", { filled: filledCount, total: fillable.length })}</Badge>
      {errorCount > 0 ? (
        <Badge tone="danger">{t.plural("reader.formIssues", errorCount, { count: errorCount })}</Badge>
      ) : null}
      <div className="flex items-center gap-1.5 ml-auto flex-wrap">
        <Button
          size="sm"
          variant={active ? "primary" : "ghost"}
          data-testid="reader-form-toggle"
          onClick={onToggleActive}
          disabled={busy}
        >
          {active ? t("reader.formHide") : t("reader.formFill")}
        </Button>
        {active ? (
          <>
            <Button
              size="sm"
              variant="ghost"
              icon={<CheckCircle2 size={13} />}
              onClick={() => void validate()}
              disabled={busy}
            >
              {t("reader.formValidate")}
            </Button>
            <Button size="sm" variant="ghost" icon={<RotateCcw size={13} />} onClick={onReset} disabled={busy}>
              {t("reader.formReset")}
            </Button>
            <Button
              size="sm"
              variant="primary"
              icon={<Save size={13} />}
              data-testid="reader-form-save"
              onClick={() => void saveFilled()}
              disabled={busy}
            >
              {t("reader.formSave")}
            </Button>
          </>
        ) : null}
      </div>
    </div>
  );
}
