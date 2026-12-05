import { getVersion } from "@tauri-apps/api/app";
import {
  CircleCheckIcon,
  CircleXIcon,
  FolderOpenIcon,
  MonitorIcon,
  MoonIcon,
  RefreshCwIcon,
  SunIcon,
} from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import type { Appearance } from "@/lib/types";
import { cn } from "@/lib/utils";

const THEMES: { value: Appearance; label: string; icon: ReactNode }[] = [
  { value: "system", label: "跟随系统", icon: <MonitorIcon /> },
  { value: "light", label: "浅色", icon: <SunIcon /> },
  { value: "dark", label: "深色", icon: <MoonIcon /> },
];

export function SettingsDialog({
  app,
  open,
  onOpenChange,
}: {
  app: Installer;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion().then(setVersion).catch(console.error);
  }, []);

  const tools = app.tools;
  const toolRows: [string, string | null | undefined][] = [
    ["Java", tools?.java],
    ["adb", tools?.adb],
    ["bundletool", tools?.bundletool],
    ["jarsigner", tools?.jarsigner],
    ["keytool", tools?.keytool],
  ];

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="gap-5 sm:max-w-[520px]">
        <DialogHeader>
          <DialogTitle>设置</DialogTitle>
          <DialogDescription>外观、工具链与本地存储。</DialogDescription>
        </DialogHeader>

        <div className="-mx-5 flex max-h-[min(520px,calc(100vh-180px))] flex-col gap-5 overflow-y-auto px-5">
          <Section title="外观">
            <div className="grid grid-cols-3 gap-2">
              {THEMES.map((theme) => (
                <button
                  key={theme.value}
                  type="button"
                  disabled={app.settingsPending}
                  onClick={() => app.setTheme(theme.value)}
                  className={cn(
                    "flex h-16 flex-col items-center justify-center gap-1.5 rounded-lg border text-xs font-medium transition-colors outline-none focus-visible:ring-[3px] focus-visible:ring-ring [&_svg]:size-4",
                    app.themeMode === theme.value
                      ? "border-primary bg-accent text-accent-foreground ring-1 ring-primary"
                      : "bg-card text-muted-foreground hover:bg-accent/50 hover:text-foreground",
                  )}
                >
                  {theme.icon}
                  {theme.label}
                </button>
              ))}
            </div>
          </Section>

          <Section
            title="工具链"
            trailing={
              <Button
                variant="outline"
                size="xs"
                disabled={app.scanning || app.busy}
                onClick={() => app.scan()}
              >
                <RefreshCwIcon className={cn(app.scanning && "animate-spin")} />
                重新检查
              </Button>
            }
          >
            <div className="overflow-hidden rounded-lg border">
              <div
                className={cn(
                  "flex items-center gap-2 border-b px-3 py-2 text-xs font-medium",
                  tools?.ready ? "bg-success/8 text-success" : "bg-destructive/6 text-destructive",
                  !tools && "bg-muted/50 text-muted-foreground",
                )}
              >
                {tools?.ready ? (
                  <CircleCheckIcon className="size-3.5" />
                ) : (
                  <CircleXIcon className="size-3.5" />
                )}
                {!tools
                  ? "正在检查…"
                  : tools.ready
                    ? "工具链已就绪"
                    : "缺少 Java、adb 或 bundletool"}
              </div>
              {toolRows.map(([name, path]) => (
                <div
                  key={name}
                  className="flex h-8 items-center gap-3 border-b px-3 text-xs last:border-b-0"
                >
                  <span className="w-20 shrink-0 font-medium">{name}</span>
                  <PathText path={path ?? null} />
                </div>
              ))}
            </div>
          </Section>

          <Section title="存储">
            <div className="divide-y overflow-hidden rounded-lg border">
              <Row
                title="日志目录"
                detail={<PathText path={app.settings?.logDirectory ?? null} />}
                action={
                  <Button
                    variant="outline"
                    size="xs"
                    disabled={app.filePending || app.settingsPending}
                    onClick={app.pickLogDirectory}
                  >
                    <FolderOpenIcon />
                    选择
                  </Button>
                }
              />
              <Row
                title="临时文件"
                detail={
                  <span className="text-muted-foreground">清理安装过程中遗留的 APK Set 目录</span>
                }
                action={
                  <Button
                    variant="outline"
                    size="xs"
                    disabled={app.cleaning || app.busy}
                    onClick={app.cleanup}
                  >
                    {app.cleaning ? "清理中…" : "立即清理"}
                  </Button>
                }
              />
            </div>
          </Section>

          <div className="flex flex-col gap-1 pb-1 text-[11px] text-muted-foreground">
            <span>AAB Installer {version}</span>
            <PathText path={app.settings?.dataDirectory ?? null} />
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function Section({
  title,
  trailing,
  children,
}: {
  title: string;
  trailing?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="flex flex-col gap-2.5">
      <div className="flex items-center justify-between">
        <h3 className="text-[13px] font-semibold">{title}</h3>
        {trailing}
      </div>
      {children}
    </section>
  );
}

function Row({ title, detail, action }: { title: string; detail: ReactNode; action: ReactNode }) {
  return (
    <div className="flex items-center gap-3 px-3 py-2.5">
      <div className="flex min-w-0 flex-1 flex-col gap-0.5 text-xs">
        <span className="text-[13px] font-medium">{title}</span>
        {detail}
      </div>
      {action}
    </div>
  );
}

function PathText({ path }: { path: string | null }) {
  if (!path) return <span className="text-destructive/80">未找到</span>;
  return (
    <Hint content={path}>
      <span
        className="min-w-0 truncate font-mono text-[11px] text-muted-foreground select-text"
        // Long paths keep their tail (the file name) visible.
        style={{ direction: "rtl", textAlign: "left" }}
      >
        <bdi>{path}</bdi>
      </span>
    </Hint>
  );
}
