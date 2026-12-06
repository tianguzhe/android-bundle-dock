import { getVersion } from "@tauri-apps/api/app";
import {
  CircleCheckIcon,
  CircleXIcon,
  FolderOpenIcon,
  LoaderCircleIcon,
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
import { type Segment, Segmented } from "@/components/ui/segmented";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import type { Appearance } from "@/lib/types";
import { cn } from "@/lib/utils";

const THEMES: Segment<Appearance>[] = [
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

        <div className="-mx-6 flex max-h-[min(520px,calc(100vh-180px))] flex-col gap-6 overflow-y-auto px-6">
          <Section title="外观">
            <Segmented
              value={app.themeMode}
              segments={THEMES}
              disabled={app.settingsPending}
              onChange={app.setTheme}
            />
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
            <div className="overflow-hidden rounded-lg bg-muted">
              <div
                className={cn(
                  "flex items-center gap-2 border-b border-background px-3 py-2 text-small font-medium",
                  tools?.ready ? "bg-accent text-accent-foreground" : "bg-destructive/8 text-destructive",
                  !tools && "bg-secondary text-muted-foreground",
                )}
              >
                {!tools ? (
                  <LoaderCircleIcon className="size-3.5 animate-spin" />
                ) : tools.ready ? (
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
                  className="flex h-9 items-center gap-3 border-b border-background px-3 text-small last:border-b-0"
                >
                  <span className="w-20 shrink-0 font-medium">{name}</span>
                  <PathText path={path ?? null} pending={!tools} />
                </div>
              ))}
            </div>
          </Section>

          <Section title="存储">
            <div className="divide-y divide-background overflow-hidden rounded-lg bg-muted">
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

          <div className="flex flex-col gap-1 pb-1 text-caption text-muted-foreground">
            <span>BundleDock {version}</span>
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
        <h3 className="text-body font-semibold">{title}</h3>
        {trailing}
      </div>
      {children}
    </section>
  );
}

function Row({ title, detail, action }: { title: string; detail: ReactNode; action: ReactNode }) {
  return (
    <div className="flex items-center gap-3 px-3 py-2.5">
      <div className="flex min-w-0 flex-1 flex-col gap-0.5 text-small">
        <span className="text-body font-medium">{title}</span>
        {detail}
      </div>
      {action}
    </div>
  );
}

function PathText({ path, pending = false }: { path: string | null; pending?: boolean }) {
  if (!path) {
    return pending ? (
      <span className="text-muted-foreground">检查中…</span>
    ) : (
      <span className="text-destructive/80">未找到</span>
    );
  }
  return (
    <Hint content={path}>
      <span
        className="min-w-0 truncate font-mono text-caption text-muted-foreground select-text"
        // Long paths keep their tail (the file name) visible.
        style={{ direction: "rtl", textAlign: "left" }}
      >
        <bdi>{path}</bdi>
      </span>
    </Hint>
  );
}
