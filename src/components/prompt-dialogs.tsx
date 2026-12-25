import { useEffect, useRef, useState } from "react";
import { Lock } from "lucide-react";
import { checkPassword } from "../lib/api";
import { useT } from "../lib/i18n";
import { useOverwritePrompt, usePasswordPrompt } from "../lib/store";
import { Button, Modal, Spinner } from "./ui";

export function OverwriteDialog() {
  const t = useT();
  const prompt = useOverwritePrompt((s) => s.prompt);
  const answer = useOverwritePrompt((s) => s.answer);
  if (!prompt) return null;
  return (
    <Modal
      title={t("overwrite.title")}
      onClose={() => answer(null)}
      footer={
        <>
          <Button variant="ghost" onClick={() => answer(null)}>
            {t("overwrite.cancel")}
          </Button>
          <Button onClick={() => answer("unique_name")}>{t("overwrite.createNew")}</Button>
          <Button variant="primary" onClick={() => answer("replace")}>
            {t("overwrite.replace")}
          </Button>
        </>
      }
    >
      <p className="text-[13.5px]">{t("overwrite.body", { name: prompt.fileName })}</p>
    </Modal>
  );
}

export function PasswordDialog() {
  const request = usePasswordPrompt((s) => s.request);
  if (!request) return null;
  // Mounting a fresh body per request resets the draft and the error flag
  // without a setState cascade.
  return <PasswordDialogBody key={request.path} />;
}

function PasswordDialogBody() {
  const t = useT();
  const request = usePasswordPrompt((s) => s.request)!;
  const answer = usePasswordPrompt((s) => s.answer);
  const [value, setValue] = useState("");
  const [checking, setChecking] = useState(false);
  const [incorrect, setIncorrect] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setTimeout(() => inputRef.current?.focus(), 50);
  }, []);

  const submit = async () => {
    if (!value) return;
    setChecking(true);
    const ok = await checkPassword(request.path, value).catch(() => false);
    setChecking(false);
    if (ok) {
      answer(value);
    } else {
      setIncorrect(true);
    }
  };

  return (
    <Modal
      title={t("passwordModal.title")}
      onClose={() => answer(null)}
      footer={
        <>
          <Button variant="ghost" onClick={() => answer(null)}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            onClick={() => void submit()}
            disabled={!value || checking}
            icon={checking ? <Spinner size={14} /> : <Lock size={14} />}
          >
            {t("passwordModal.unlock")}
          </Button>
        </>
      }
    >
      <p className="text-[13.5px] mb-4">{t("passwordModal.body", { name: request.name })}</p>
      <input
        ref={inputRef}
        className="input"
        type="password"
        value={value}
        placeholder={t("passwordModal.placeholder")}
        onChange={(event) => {
          setValue(event.target.value);
          setIncorrect(false);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") void submit();
        }}
      />
      {incorrect ? (
        <p className="text-xs mt-2" style={{ color: "var(--danger)" }}>
          {t("passwordModal.incorrect")}
        </p>
      ) : null}
      <p className="text-xs muted mt-3 flex items-center gap-1.5">
        <Lock size={12} /> {t("files.passwordNote")}
      </p>
    </Modal>
  );
}
