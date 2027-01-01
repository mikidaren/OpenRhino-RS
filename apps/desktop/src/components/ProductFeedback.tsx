import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { MessageSquarePlus } from "lucide-react";
import packageJson from "../../package.json";
import type { AppLanguage } from "../i18n";
import "./ProductFeedback.css";

export function feedbackEndpoint(raw = import.meta.env.VITE_TOMO_FEEDBACK_URL as string | undefined) {
  if (!raw) return null;
  try {
    const url = new URL(raw);
    if (url.username || url.password || url.search || url.hash || url.pathname !== "/") return null;
    if (url.protocol !== "https:" && !(import.meta.env.DEV && url.protocol === "http:" && ["localhost", "127.0.0.1"].includes(url.hostname))) return null;
    return new URL("/feedback", url).href;
  } catch { return null; }
}

export function ProductFeedback({ language = "en", compact = false }: { language?: AppLanguage; compact?: boolean }) {
  const zh = language === "zh-CN", id = useId();
  const label = zh ? "反馈" : "Feedback";
  const endpoint = feedbackEndpoint();
  const dialog = useRef<HTMLDialogElement>(null), button = useRef<HTMLButtonElement>(null);
  const requestId = useRef<string>();
  const busy = useRef(false);
  const [open, setOpen] = useState(false), [category, setCategory] = useState("bug");
  const [subject, setSubject] = useState(""), [message, setMessage] = useState(""), [consent, setConsent] = useState(false);
  const [status, setStatus] = useState<"idle" | "sending" | "success" | "error" | "rate">("idle");
  useEffect(() => { if (open && !dialog.current?.open) dialog.current?.showModal(); }, [open]);
  function changed() { requestId.current = undefined; setStatus("idle"); }
  function close() { if (!busy.current) dialog.current?.close(); }
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!endpoint || busy.current || !consent || !subject.trim() || !message.trim()) return;
    busy.current = true; setStatus("sending");
    const controller = new AbortController();
    const timeout = window.setTimeout(() => controller.abort(), 15_000);
    try {
      requestId.current ??= crypto.randomUUID();
      const response = await fetch(endpoint, { method: "POST", signal: controller.signal, credentials: "omit", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: requestId.current, category, subject: subject.trim(), message: message.trim(), version: packageJson.version, consent: true }) });
      if (response.status === 429) { setStatus("rate"); return; }
      if (!response.ok || (await response.json()).accepted !== true) throw new Error("Feedback not accepted");
      setStatus("success"); setSubject(""); setMessage(""); setConsent(false); requestId.current = undefined;
    } catch { setStatus("error"); }
    finally { clearTimeout(timeout); busy.current = false; }
  }
  return <>
    <button ref={button} type="button" className="tomo-feedback-trigger" title={label} aria-label={label} aria-haspopup="dialog" onClick={() => { setOpen(true); setStatus("idle"); }}>
      <MessageSquarePlus aria-hidden="true" size={18}/>{!compact && <span>{label}</span>}
    </button>
    {open && <dialog ref={dialog} className="tomo-feedback-dialog" aria-labelledby={id}
      onClose={() => { setOpen(false); button.current?.focus(); }}
      onCancel={e => { e.preventDefault(); close(); }}
      onKeyDown={e => { e.stopPropagation(); if (e.key === "Escape" && !e.nativeEvent.isComposing) { e.preventDefault(); close(); } }}>
      <h2 id={id}>{zh ? "向 TOMO3D 发送反馈" : "Send TOMO3D feedback"}</h2>
      <p>{zh ? "反馈每 12 小时汇总至公开 GitHub Issues，可能延迟。请勿填写个人信息、密钥或私有项目内容；不会自动上传模型、日志或截图。" : "Feedback is batched into public GitHub Issues every 12 hours; scheduling may be delayed. Never enter personal information, secrets or private project content. Models, logs and screenshots are not uploaded."}</p>
      {!endpoint && <p role="status">{zh ? "自动反馈服务尚未配置。可自行前往" : "The automatic feedback service is not configured. You may visit"} <a href="https://github.com/mikidaren/TOMO3D/issues/new" target="_blank" rel="noreferrer noopener">GitHub Issues</a>.</p>}
      <form onSubmit={submit}>
        <fieldset disabled={status === "sending"}>
          <label>{zh ? "类型" : "Type"}<select value={category} onChange={e => { setCategory(e.target.value); changed(); }}><option value="bug">{zh ? "问题反馈" : "Bug report"}</option><option value="feature">{zh ? "功能建议" : "Feature request"}</option></select></label>
          <label>{zh ? "标题" : "Title"}<input required maxLength={120} value={subject} onChange={e => { setSubject(e.target.value); changed(); }}/></label>
          <label>{zh ? "详情" : "Details"}<textarea required maxLength={2000} rows={6} value={message} onChange={e => { setMessage(e.target.value); changed(); }}/></label>
          <label className="tomo-feedback-consent"><input required type="checkbox" checked={consent} onChange={e => { setConsent(e.target.checked); changed(); }}/>{zh ? "我同意将上述内容与软件版本公开发布到 GitHub Issues。" : "I consent to publicly publishing the above content and app version on GitHub Issues."}</label>
        </fieldset>
        <p role="status" aria-live="polite">{status === "success" ? (zh ? "已进入反馈队列，请等待定时汇总。" : "Feedback queued for the scheduled digest.") : status === "error" ? (zh ? "未确认提交成功，请保留内容后重试。" : "Submission was not confirmed. Your text is retained; please retry.") : status === "rate" ? (zh ? "提交频率过高，请稍后重试。" : "Too many submissions. Please retry later.") : status === "sending" ? (zh ? "正在发送…" : "Sending…") : ""}</p>
        <div className="tomo-feedback-actions"><button type="button" onClick={close} disabled={status==="sending"}>{zh ? "关闭" : "Close"}</button><button type="submit" disabled={!endpoint || !consent || !subject.trim() || !message.trim() || status === "sending"}>{zh ? "提交反馈" : "Submit feedback"}</button></div>
      </form>
    </dialog>}
  </>;
}
