import { KeyRoundIcon, WandSparklesIcon } from "lucide-react";
import type { ReactNode } from "react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { Installer } from "@/hooks/use-installer";

export function ConfirmDialogs({ app }: { app: Installer }) {
  return (
    <>
      <Confirm
        open={!!app.debugConfirm}
        icon={<WandSparklesIcon />}
        title="使用自动调试签名？"
        description="本次将使用本机调试密钥。如果设备上已安装不同签名的同名应用，Android 会拒绝覆盖安装。"
        confirmLabel="继续安装"
        onConfirm={app.confirmDebug}
        onCancel={app.dismissDebugConfirm}
      />
      <Confirm
        open={!!app.signingIssue}
        icon={<KeyRoundIcon />}
        title="请完善自定义 Keystore 配置"
        description={app.signingIssue ?? ""}
        confirmLabel="去配置"
        cancelLabel="关闭"
        onConfirm={app.resolveSigningIssue}
        onCancel={app.dismissSigningIssue}
      />
    </>
  );
}

function Confirm({
  open,
  icon,
  title,
  description,
  confirmLabel,
  cancelLabel = "取消",
  onConfirm,
  onCancel,
}: {
  open: boolean;
  icon: ReactNode;
  title: string;
  description: string;
  confirmLabel: string;
  cancelLabel?: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onCancel()}>
      <DialogContent showClose={false} className="sm:max-w-[420px]">
        <div className="flex gap-4">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-secondary text-foreground [&_svg]:size-[18px]">
            {icon}
          </span>
          <DialogHeader className="pt-1 pr-0">
            <DialogTitle>{title}</DialogTitle>
            <DialogDescription>{description}</DialogDescription>
          </DialogHeader>
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onCancel}>
            {cancelLabel}
          </Button>
          <Button autoFocus onClick={onConfirm}>
            {confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
