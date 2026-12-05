import { MoonIcon, SettingsIcon, SunIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { cn } from "@/lib/utils";

// macOS draws traffic lights over the web content (titleBarStyle: Overlay).
const isMac = navigator.userAgent.includes("Mac");

export function TitleBar({ app, onOpenSettings }: { app: Installer; onOpenSettings: () => void }) {
  return (
    <header
      data-tauri-drag-region
      className={cn(
        "flex h-12 shrink-0 items-center gap-2 border-b bg-sidebar/80 pr-3 backdrop-blur",
        isMac ? "pl-[84px]" : "pl-4",
      )}
    >
      <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-2">
        <img src="/app-icon.png" alt="" className="pointer-events-none size-5" draggable={false} />
        <span data-tauri-drag-region className="truncate text-[13px] font-semibold">
          AAB Installer
        </span>
      </div>
      <Hint content={app.dark ? "切换到浅色" : "切换到深色"}>
        <Button
          variant="ghost"
          size="icon-sm"
          disabled={app.settingsPending}
          onClick={app.toggleTheme}
          aria-label="切换主题"
        >
          {app.dark ? <SunIcon /> : <MoonIcon />}
        </Button>
      </Hint>
      <Hint content="设置">
        <Button variant="ghost" size="icon-sm" onClick={onOpenSettings} aria-label="设置">
          <SettingsIcon />
        </Button>
      </Hint>
    </header>
  );
}
