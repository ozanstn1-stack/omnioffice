import { Link2 } from "lucide-react";
import { ToolButton } from "../office-ui";
import { useT } from "../../lib/i18n";
import { safeHref } from "../writer/writerDom";

export function ImpressLinkButton({
  currentLink,
  onApply,
}: {
  currentLink: string | null | undefined;
  onApply: (link: string | null) => void;
}) {
  const t = useT();
  const handleClick = () => {
    const raw = window.prompt(t("impress.linkPrompt"), currentLink ?? "https://");
    if (raw === null) return;
    const trimmed = raw.trim();
    if (!trimmed) {
      onApply(null);
      return;
    }
    const safe = safeHref(trimmed);
    if (safe) onApply(safe);
  };

  return (
    <ToolButton
      keepFocus
      icon={<Link2 size={14} />}
      title={t("impress.insertLink")}
      active={Boolean(currentLink)}
      onClick={handleClick}
    />
  );
}
