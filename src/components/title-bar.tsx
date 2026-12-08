import { MoonIcon, SendIcon, SettingsIcon, SunIcon } from "lucide-react";

import { DevicePicker } from "@/components/device-picker";
import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { cn } from "@/lib/utils";

// macOS draws traffic lights over the web content (titleBarStyle: Overlay).
const isMac = navigator.userAgent.includes("Mac");

export function TitleBar({
  app,
  roomDropOpen,
  onToggleRoomDrop,
  onOpenSettings,
}: {
  app: Installer;
  roomDropOpen: boolean;
  onToggleRoomDrop: () => void;
  onOpenSettings: () => void;
}) {
  return (
    <header
      data-tauri-drag-region
      className={cn(
        "flex h-14 shrink-0 items-center gap-1.5 pr-4",
        isMac ? "pl-[80px]" : "pl-4",
      )}
    >
      <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-2.5">
        <img src="/app-icon.png" alt="" className="pointer-events-none size-8" draggable={false} />
        <span data-tauri-drag-region className="truncate text-title font-semibold tracking-tight">
          BundleDock
        </span>
      </div>
      <DevicePicker app={app} />
      <span className="mx-1.5 h-4 w-px bg-border" />
      <Hint content={roomDropOpen ? "隐藏 RoomDrop 快传" : "打开 RoomDrop 快传"}>
        <Button
          variant="ghost"
          size="icon-sm"
          className={cn(
            "text-muted-foreground hover:text-foreground",
            roomDropOpen &&
              "bg-accent text-accent-foreground hover:bg-accent hover:text-accent-foreground",
          )}
          onClick={onToggleRoomDrop}
          aria-label={roomDropOpen ? "隐藏 RoomDrop 快传" : "打开 RoomDrop 快传"}
          aria-pressed={roomDropOpen}
        >
          <SendIcon />
        </Button>
      </Hint>
      <Hint content={app.dark ? "切换到浅色" : "切换到深色"}>
        <Button
          variant="ghost"
          size="icon-sm"
          className="text-muted-foreground hover:text-foreground"
          disabled={app.settingsPending}
          onClick={app.toggleTheme}
          aria-label="切换主题"
        >
          {app.dark ? <SunIcon /> : <MoonIcon />}
        </Button>
      </Hint>
      <Hint content="设置">
        <Button
          variant="ghost"
          size="icon-sm"
          className="text-muted-foreground hover:text-foreground"
          onClick={onOpenSettings}
          aria-label="设置"
        >
          <SettingsIcon />
        </Button>
      </Hint>
    </header>
  );
}
