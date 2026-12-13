import type { AppLanguage } from "../i18n";

// Focus only: this shortcut must never run Open or modify the command line.
function visibleOpen(root: HTMLElement | null) {
  const button = root?.querySelector<HTMLButtonElement>('.standard-tools button[data-command="Open"]');
  if (!button || button.disabled) return;
  const r = button.getBoundingClientRect();
  if (r.width && r.height && button.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))) return button;
}

export function SkipToStandard({ lang }: { lang: AppLanguage }) {
  return <button type="button" className="skip-to-standard"
    onFocus={({currentTarget:link})=>{
      if (!visibleOpen(link.parentElement)) link.parentElement?.querySelector<HTMLButtonElement>(".rhino-menu__top")?.focus();
    }}
    onKeyDown={e=>{
      if (e.key === "Enter" || e.key === " " || e.key === "Tab") e.stopPropagation();
    }}
    onClick={({currentTarget:link})=>{
      const target = visibleOpen(link.parentElement);
      if (!target) return;
      const back = (e: KeyboardEvent) => {
        if (e.key !== "Escape" || e.isComposing || e.defaultPrevented || !link.isConnected) return;
        e.preventDefault();
        e.stopPropagation();
        link.focus();
      };
      target.addEventListener("keydown", back);
      target.addEventListener("blur", () => target.removeEventListener("keydown", back), { once: true });
      target.focus({preventScroll:true});
    }}>
    {lang === "zh-CN" ? "跳至常用工具" : "Skip to standard tools"}
  </button>;
}
