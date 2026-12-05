import { CircleStopIcon, PlayIcon, ScissorsIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";

export function ActionBar({ app }: { app: Installer }) {
  const blocked = !app.editable || app.scanning || !app.bundle || !app.selectedDevice;

  return (
    <div className="shrink-0 border-t bg-sidebar p-4">
      {app.busy ? (
        <Button
          variant="outline"
          size="lg"
          className="w-full text-destructive hover:bg-destructive/10 hover:text-destructive"
          disabled={app.cancelling}
          onClick={app.cancel}
        >
          <CircleStopIcon />
          {app.cancelling ? "正在取消…" : "取消操作"}
        </Button>
      ) : (
        <div className="grid grid-cols-[auto_1fr] gap-2">
          <Hint content="移除混淆映射并重签，同时在原 AAB 目录保存新的 AAB 和 APK Set">
            {/* Wrapper keeps the tooltip working while the button is disabled. */}
            <span className="flex">
              <Button
                variant="outline"
                size="lg"
                className="px-4"
                disabled={blocked}
                onClick={() => app.requestInstall(true)}
              >
                <ScissorsIcon />
                删除映射后安装
              </Button>
            </span>
          </Hint>
          <Button size="lg" disabled={blocked} onClick={() => app.requestInstall(false)}>
            <PlayIcon className="fill-current" />
            开始安装
          </Button>
        </div>
      )}
    </div>
  );
}
