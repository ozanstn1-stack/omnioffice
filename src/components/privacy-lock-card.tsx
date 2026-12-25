import { useEffect, useState } from "react";
import { Lock } from "lucide-react";
import { Badge, Button, Card } from "./ui";
import { useT } from "../lib/i18n";
import { usePrivacyLock } from "../lib/privacy-lock";
import { reportError, useToasts } from "../lib/store";

export function PrivacyLockCard() {
  const t = useT();
  const status = usePrivacyLock((s) => s.status);
  const hydrate = usePrivacyLock((s) => s.hydrate);
  const configure = usePrivacyLock((s) => s.configure);
  const clear = usePrivacyLock((s) => s.clear);
  const lockNow = usePrivacyLock((s) => s.lockNow);
  const pushToast = useToasts((s) => s.push);

  const [pin, setPin] = useState("");
  const [confirmPin, setConfirmPin] = useState("");
  const [currentPin, setCurrentPin] = useState("");
  const [vaultOnly, setVaultOnly] = useState(status.vaultOnly);
  const [autoLockMinutes, setAutoLockMinutes] = useState(status.autoLockMinutes);
  const [blockScreenshots, setBlockScreenshots] = useState(status.blockScreenshots);
  const [biometricEnabled, setBiometricEnabled] = useState(status.biometricEnabled);
  const [busy, setBusy] = useState(false);

  const [prevStatus, setPrevStatus] = useState(status);
  if (status !== prevStatus) {
    setPrevStatus(status);
    setVaultOnly(status.vaultOnly);
    setAutoLockMinutes(status.autoLockMinutes);
    setBlockScreenshots(status.blockScreenshots);
    setBiometricEnabled(status.biometricEnabled);
  }

  useEffect(() => {
    void hydrate();
  }, [hydrate]);

  const save = async () => {
    if (pin && pin !== confirmPin) {
      pushToast({ kind: "error", title: t("privacyLock.pinMismatch") });
      return;
    }
    if (!status.enabled && pin.trim().length < 4) {
      pushToast({ kind: "error", title: t("privacyLock.pinTooShort") });
      return;
    }
    setBusy(true);
    try {
      await configure({
        enabled: true,
        pin: pin.trim() || null,
        currentPin: currentPin.trim() || null,
        vaultOnly,
        autoLockMinutes,
        blockScreenshots,
        biometricEnabled,
      });
      setPin("");
      setConfirmPin("");
      setCurrentPin("");
      pushToast({ kind: "success", title: t("privacyLock.saved") });
    } catch (error) {
      reportError(error, t);
    } finally {
      setBusy(false);
    }
  };

  const disable = async () => {
    setBusy(true);
    try {
      await clear(currentPin.trim() || null);
      setPin("");
      setConfirmPin("");
      setCurrentPin("");
      pushToast({ kind: "success", title: t("privacyLock.disabled") });
    } catch (error) {
      reportError(error, t);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div data-testid="privacy-lock-card">
      <Card className="p-5 flex flex-col gap-4">
        <div className="flex items-center justify-between gap-2 flex-wrap">
          <h3 className="font-semibold flex items-center gap-2">
            <Lock size={16} style={{ color: "var(--accent)" }} /> {t("privacyLock.settingsTitle")}
          </h3>
          <Badge tone={status.enabled ? "ok" : "default"}>
            {status.enabled ? t("privacyLock.statusEnabled") : t("privacyLock.statusDisabled")}
          </Badge>
        </div>
        <p className="text-xs muted">{t("privacyLock.settingsHint")}</p>

        {status.enabled ? (
          <div>
            <label className="label" htmlFor="pl-current-pin">
              {t("privacyLock.currentPin")}
            </label>
            <input
              id="pl-current-pin"
              type="password"
              inputMode="numeric"
              className="input w-full"
              value={currentPin}
              maxLength={32}
              onChange={(event) => setCurrentPin(event.target.value)}
            />
          </div>
        ) : null}

        <div className="grid gap-3" style={{ gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))" }}>
          <div>
            <label className="label" htmlFor="pl-new-pin">
              {status.enabled ? t("privacyLock.changePin") : t("privacyLock.newPin")}
            </label>
            <input
              id="pl-new-pin"
              type="password"
              inputMode="numeric"
              className="input w-full"
              value={pin}
              maxLength={32}
              onChange={(event) => setPin(event.target.value)}
            />
          </div>
          <div>
            <label className="label" htmlFor="pl-confirm-pin">
              {t("privacyLock.confirmPin")}
            </label>
            <input
              id="pl-confirm-pin"
              type="password"
              inputMode="numeric"
              className="input w-full"
              value={confirmPin}
              maxLength={32}
              onChange={(event) => setConfirmPin(event.target.value)}
            />
          </div>
        </div>

        <div className="grid gap-3" style={{ gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))" }}>
          <div>
            <label className="label" htmlFor="pl-scope">
              {t("privacyLock.scope")}
            </label>
            <select
              id="pl-scope"
              className="select w-full"
              value={vaultOnly ? "vault" : "app"}
              onChange={(event) => setVaultOnly(event.target.value === "vault")}
            >
              <option value="app">{t("privacyLock.scopeApp")}</option>
              <option value="vault">{t("privacyLock.scopeVault")}</option>
            </select>
          </div>
          <div>
            <label className="label" htmlFor="pl-timeout">
              {t("privacyLock.autoLock")}
            </label>
            <select
              id="pl-timeout"
              className="select w-full"
              value={autoLockMinutes}
              onChange={(event) => setAutoLockMinutes(Number(event.target.value))}
            >
              <option value={0}>{t("privacyLock.autoLockOff")}</option>
              <option value={1}>1 {t("privacyLock.minutes")}</option>
              <option value={5}>5 {t("privacyLock.minutes")}</option>
              <option value={15}>15 {t("privacyLock.minutes")}</option>
              <option value={30}>30 {t("privacyLock.minutes")}</option>
            </select>
          </div>
        </div>

        <label className="checkbox">
          <input
            type="checkbox"
            checked={blockScreenshots}
            onChange={(event) => setBlockScreenshots(event.target.checked)}
          />
          <span>{t("privacyLock.blockScreenshots")}</span>
        </label>

        {status.biometricAvailable ? (
          <label className="checkbox">
            <input
              type="checkbox"
              checked={biometricEnabled}
              onChange={(event) => setBiometricEnabled(event.target.checked)}
            />
            <span>{t("privacyLock.enableBiometric")}</span>
          </label>
        ) : null}

        <div className="flex items-center gap-2 flex-wrap">
          <Button size="sm" variant="primary" disabled={busy} onClick={() => void save()}>
            {status.enabled ? t("privacyLock.update") : t("privacyLock.enable")}
          </Button>
          {status.enabled ? (
            <>
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => lockNow()}>
                {t("privacyLock.lockNow")}
              </Button>
              <Button size="sm" variant="danger" disabled={busy} onClick={() => void disable()}>
                {t("privacyLock.disable")}
              </Button>
            </>
          ) : null}
        </div>
      </Card>
    </div>
  );
}
