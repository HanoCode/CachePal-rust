import { useState } from "react";
import { Clipboard as WailsClipboard } from "@wailsio/runtime";
import { t } from "@/lib/i18n";
import { Check, Clipboard, Mail } from "lucide-react";
import { QQIcon, WeChatIcon, GitHubIcon } from "@/components/icons/SocialIcons";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { siteInfo } from "@/lib/siteInfo";
import { openExternal } from "@/lib/links";
import { copyText } from "@/lib/clipboard";
import { showToast } from "@/stores/toastStore";

type Tab = "qq" | "wechat";

/** 社群弹窗：QQ 群 / 公众号切换 + 二维码 + 群号复制 + 反馈入口。 */
export function CommunityModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const [tab, setTab] = useState<Tab>("qq");
  const [copied, setCopied] = useState(false);
  const groupNo: string = tab === "qq" ? siteInfo.community.qqGroupNo : siteInfo.community.wechatAccount;
  const canCopy = Boolean(groupNo);

  const copy = async () => {
    if (!canCopy) return;
    // 先切换 UI，避免 WebView 剪贴板 API 被拒/挂起时状态不更新。
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
    try {
      await WailsClipboard.SetText(groupNo);
      showToast(t("群号复制成功"), "success");
    } catch {
      const ok = await copyText(groupNo);
      showToast(t(ok ? "群号复制成功" : "复制失败，请手动复制"), ok ? "success" : "error");
    }
  };

  return (
    <Modal open={open} onClose={onClose} label={t("加入 CachePal 社群")} width={440}>
      <h2 className="text-center text-lg font-semibold">{t("加入 CachePal 社群")}</h2>
      <p className="mt-2 text-center text-xs text-text-secondary">
        {t("交流反馈问题 · 体验最新版本 · 探索实用功能")}
      </p>

      <div className="mt-5 flex gap-1 rounded-lg bg-surface-2 p-1">
        {(
          [
            { key: "qq", label: t("QQ 群"), Icon: QQIcon },
            { key: "wechat", label: t("微信公众号"), Icon: WeChatIcon },
          ] as const
        ).map(({ key, label, Icon }) => (
          <button
            key={key}
            type="button"
            onClick={() => {
              setTab(key);
              setCopied(false);
            }}
            className={`icon-tilt focus-ring interactive flex h-[var(--control-h)] flex-1 items-center justify-center gap-1.5 rounded-md text-xs ${
              tab === key ? "bg-surface font-medium text-accent shadow-sm" : "text-text-secondary hover:text-text"
            }`}
          >
            <Icon size={14} />
            {label}
          </button>
        ))}
      </div>

      {/* 二维码：两个 tab 均已提供；QQ 群码为深色底，需匹配背景色。资源放 public/qr/。 */}
      <img
        src={tab === "qq" ? siteInfo.community.qqGroupQr : siteInfo.community.wechatQr}
        alt={t(tab === "qq" ? "QQ 群二维码" : "微信公众号二维码")}
        className={`mx-auto mt-4 block aspect-square w-56 rounded-xl object-contain p-1 ${tab === "qq" ? "bg-[#28272c]" : "bg-white"}`}
      />

      {/* 固定高度：QQ（群号+复制）与公众号（纯文字）两分支行高一致，避免切换时弹窗高度跳动。 */}
      <div className="mt-4 flex h-6 items-center justify-center gap-2 text-sm">
        {canCopy ? (
          <>
            <span className="text-text-secondary">{t(tab === "qq" ? "QQ 群号" : "公众号")}</span>
            <span className="tabular font-medium">{groupNo}</span>
            <button
              type="button"
              onClick={() => void copy()}
              className="icon-tilt focus-ring interactive inline-flex min-w-[76px] items-center justify-center rounded-md bg-surface-2 px-2 py-1 text-2xs text-text-secondary hover:text-accent"
            >
              <span key={copied ? "copied" : "idle"} className="copy-swap inline-flex items-center gap-1">
                {copied ? <Check size={12} className="copy-check-pop" /> : <Clipboard size={12} />}
                {copied ? t("已复制") : t("复制")}
              </span>
            </button>
          </>
        ) : (
          <span className="text-xs text-text-secondary">{t("扫码关注公众号")}</span>
        )}
      </div>

      <div className="mt-5 flex items-center gap-3">
        <span className="h-px flex-1 bg-border" />
        <span className="text-2xs text-text-muted">{t("意见反馈")}</span>
        <span className="h-px flex-1 bg-border" />
      </div>
      <div className="mt-3 grid grid-cols-2 gap-2">
        <Button
          variant="secondary"
          disabled={!siteInfo.community.issuesUrl}
          onClick={() => siteInfo.community.issuesUrl && openExternal(siteInfo.community.issuesUrl)}
        >
          <GitHubIcon size={14} />
          {t("GitHub Issues")}
        </Button>
        <Button
          variant="secondary"
          disabled={!siteInfo.community.email}
          onClick={() => siteInfo.community.email && openExternal(`mailto:${siteInfo.community.email}`)}
        >
          <Mail size={14} />
          {t("给作者发邮件")}
        </Button>
      </div>
    </Modal>
  );
}
