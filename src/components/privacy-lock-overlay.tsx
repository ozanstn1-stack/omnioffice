import { useEffect, useRef, useState, type FormEvent } from "react";
import { Fingerprint, Lock } from "lucide-react";
import { Button, Card } from "./ui";
import { useT } from "../lib/i18n";
import { usePrivacyLock } from "../lib/privacy-lock";

export function PrivacyLockOverlay() {
  const t = useT();
  const status = usePrivacyLock((s) => s.status);
  const verifyPin = usePrivacyLock((s) => s.verifyPin);
  const unlockBiometric = usePrivacyLock((s) => s.unlockBiometric);
  const inputRef = useRef<HTMLInputElement>(null);
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [nowMs, setNowMs] = useState(() => Date.now());

  const cooldownSeconds = Math.max(0, Math.ceil((status.lockedUntilEpochMs - nowMs) / 1000));

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    if (status.lockedUntilEpochMs <= Date.now()) return;
    const timer = window.setInterval(() => setNowMs(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, [status.lockedUntilEpochMs]);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!pin.trim() || cooldownSeconds > 0 || busy) return;
    setBusy(true);
    setError("");
    try {
      const result = await verifyPin(pin);
      if (!result.unlocked) {
        setPin("");
        const wait = Math.max(0, Math.ceil((result.lockedUntilEpochMs - Date.now()) / 1000));
        setNowMs(Date.now());
        setError(wait > 0 ? t("privacyLock.cooldown", { seconds: wait }) : t("privacyLock.wrongPin"));
      }
    } catch {
      setError(t("privacyLock.wrongPin"));
    } finally {
      setBusy(false);
    }
  };

  const tryBiometric = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const ok = await unlockBiometric(t("privacyLock.title"), t("privacyLock.subtitle"));
      if (!ok) setError(t("privacyLock.biometricFailed"));
    } catch {
      setError(t("privacyLock.biometricFailed"));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-[100] flex items-center justify-center p-4"
      style={{ background: "rgba(10, 12, 18, 0.92)", backdropFilter: "blur(8px)" }}
      role="dialog"
      aria-modal="true"
      aria-label={t("privacyLock.title")}
      data-testid="privacy-lock-overlay"
    >
      <Card className="w-full max-w-sm p-6 flex flex-col gap-4">
        <div className="flex flex-col items-center gap-2 text-center">
          <span
            className="flex h-12 w-12 items-center justify-center rounded-full"
            style={{ background: "var(--accent-soft, rgba(99,102,241,0.16))", color: "var(--accent)" }}
          >
            <Lock size={22} />
          </span>
          <h2 className="text-lg font-semibold">{t("privacyLock.title")}</h2>
          <p className="text-xs muted">{t("privacyLock.subtitle")}</p>
        </div>

        <form className="flex flex-col gap-3" onSubmit={(event) => void submit(event)}>
          <div>
            <label className="label" htmlFor="privacy-lock-pin">
              {t("privacyLock.pinLabel")}
            </label>
            <input
              ref={inputRef}
              id="privacy-lock-pin"
              type="password"
              inputMode="numeric"
              autoComplete="current-password"
              className="input w-full"
              value={pin}
              maxLength={32}
              disabled={busy || cooldownSeconds > 0}
              placeholder={t("privacyLock.pinPlaceholder")}
              onChange={(event) => setPin(event.target.value)}
              data-testid="privacy-lock-pin-input"
            />
          </div>

          {error || cooldownSeconds > 0 ? (
            <p className="text-xs" style={{ color: "var(--danger)" }} role="alert">
              {cooldownSeconds > 0 ? t("privacyLock.cooldown", { seconds: cooldownSeconds }) : error}
            </p>
          ) : null}

          <Button
            type="submit"
            variant="primary"
            disabled={busy || cooldownSeconds > 0 || !pin.trim()}
            data-testid="privacy-lock-unlock"
          >
            {t("privacyLock.unlock")}
          </Button>
        </form>

        {status.biometricEnabled && status.biometricAvailable ? (
          <Button
            variant="ghost"
            icon={<Fingerprint size={16} />}
            disabled={busy}
            onClick={() => void tryBiometric()}
            data-testid="privacy-lock-biometric"
          >
            {t("privacyLock.useBiometric")}
          </Button>
        ) : null}
      </Card>
    </div>
  );
}
