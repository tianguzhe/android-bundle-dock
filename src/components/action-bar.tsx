import { CircleStopIcon, EraserIcon, PlayIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";

export function ActionBar({ app }: { app: Installer }) {
  const blocked = !app.editable || app.scanning || !app.bundle || !app.selectedDevice;

  return (
    <div className="shrink-0">
      {app.busy ? (
        <Button
          variant="outline"
          className="h-14 w-full rounded-lg text-title text-destructive hover:text-destructive"
          disabled={app.cancelling}
          onClick={app.cancel}
        >
          <CircleStopIcon />
          {app.cancelling ? "正在取消…" : "取消安装"}
        </Button>
      ) : app.apkMode ? (
        <Button
          className="install-primary h-14 w-full rounded-lg text-title font-semibold"
          disabled={blocked}
          onClick={() => app.requestInstall(false)}
        >
          <PlayIcon className="size-5 fill-current" />
          开始安装
        </Button>
      ) : (
        <div className="grid grid-cols-[auto_1fr] gap-3">
          <Button
            variant="outline"
            className="h-14 rounded-lg bg-card px-4 hover:bg-secondary"
            disabled={blocked}
            onClick={() => app.requestInstall(false)}
          >
            <PlayIcon className="fill-current" />
            开始安装
          </Button>
          <Hint content="移除混淆映射并重新签名，在原 AAB 所在目录另存新的 AAB 和 APK Set 后安装">
            {/* Wrapper keeps the tooltip working while the button is disabled. */}
            <span className="flex">
              <Button
                className="install-primary h-14 w-full rounded-lg text-title font-semibold"
                disabled={blocked}
                onClick={() => app.requestInstall(true)}
              >
                <EraserIcon className="size-5" />
                删除映射后安装
              </Button>
            </span>
          </Hint>
        </div>
      )}
    </div>
  );
}
