import { CircleStopIcon, PlayIcon } from "lucide-react";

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
      ) : (
        <div className="grid grid-cols-[auto_1fr] gap-3">
          <Hint content="移除混淆映射并重新签名，在原 AAB 所在目录另存新的 AAB 和 APK Set 后安装">
            {/* Wrapper keeps the tooltip working while the button is disabled. */}
            <span className="flex">
              <Button
                variant="secondary"
                className="h-14 rounded-lg px-5"
                disabled={blocked}
                onClick={() => app.requestInstall(true)}
              >
                删除映射后安装
              </Button>
            </span>
          </Hint>
          {/* M3 Extended FAB: the primary action of the screen. */}
          <Button
            className="h-14 rounded-lg text-title shadow-md shadow-primary/30 disabled:shadow-none"
            disabled={blocked}
            onClick={() => app.requestInstall(false)}
          >
            <PlayIcon className="size-5 fill-current" />
            开始安装
          </Button>
        </div>
      )}
    </div>
  );
}
