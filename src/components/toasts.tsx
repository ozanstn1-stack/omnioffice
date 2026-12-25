import { CheckCircle2, X, XCircle } from "lucide-react";
import { useT } from "../lib/i18n";
import { useToasts } from "../lib/store";
import { IconButton } from "./ui";

export function Toasts() {
  const t = useT();
  const toasts = useToasts((s) => s.toasts);
  const dismiss = useToasts((s) => s.dismiss);
  return (
    <div className="toast-host">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className="toast fade-in"
          style={{
            borderLeftColor:
              toast.kind === "error" ? "var(--danger)" : toast.kind === "success" ? "var(--ok)" : "var(--accent)",
          }}
          role="status"
        >
          {toast.kind === "error" ? (
            <XCircle size={16} style={{ color: "var(--danger)", marginTop: 1 }} />
          ) : (
            <CheckCircle2 size={16} style={{ color: "var(--ok)", marginTop: 1 }} />
          )}
          <div className="flex-1 min-w-0">
            <p className="font-semibold text-[13px]">{toast.title}</p>
            {toast.detail ? <p className="text-xs muted break-words">{toast.detail}</p> : null}
          </div>
          <IconButton label={t("common.dismiss")} onClick={() => dismiss(toast.id)}>
            <X size={14} />
          </IconButton>
        </div>
      ))}
    </div>
  );
}
