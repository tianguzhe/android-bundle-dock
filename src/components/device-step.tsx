import {
  CheckIcon,
  ChevronsUpDownIcon,
  LoaderCircleIcon,
  RefreshCwIcon,
  SmartphoneIcon,
  TriangleAlertIcon,
} from "lucide-react";
import { type ReactNode, useState } from "react";

import { IconTile, Step } from "@/components/step";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { Installer } from "@/hooks/use-installer";
import { cn } from "@/lib/utils";

type Tone = "ok" | "warn" | "error" | "idle";

const DOT: Record<Tone, string> = {
  ok: "bg-success shadow-[0_0_0_3px] shadow-success/20",
  warn: "bg-warning",
  error: "bg-destructive",
  idle: "bg-muted-foreground/40",
};

function describe(app: Installer): { title: string; detail: string; tone: Tone } {
  if (app.scanning) {
    return { title: "正在检测设备…", detail: "通过 adb 查找已连接的设备", tone: "idle" };
  }
  if (app.selectedDevice) {
    return { title: app.selectedDevice.name, detail: app.selectedDevice.serial, tone: "ok" };
  }
  if (app.deviceError) return { title: "设备检测失败", detail: app.deviceError, tone: "error" };
  if (app.devices.length > 0) {
    return { title: "设备未授权", detail: "请在手机上允许 USB 调试", tone: "warn" };
  }
  return { title: "未连接设备", detail: "连接 Android 设备并开启 USB 调试", tone: "idle" };
}

export function DeviceStep({ app }: { app: Installer }) {
  const [open, setOpen] = useState(false);
  const { title, detail, tone } = describe(app);
  const others = app.devices.length - (app.selectedDevice ? 1 : 0);

  return (
    <Step
      number={2}
      title="目标设备"
      done={!!app.selectedDevice}
      trailing={
        others > 0 && (
          <span className="text-xs text-muted-foreground">另有 {others} 台</span>
        )
      }
    >
      <button
        type="button"
        disabled={app.busy}
        onClick={() => setOpen(true)}
        className={cn(
          "flex items-center gap-3 rounded-xl border bg-card p-3 text-left shadow-xs transition-colors outline-none",
          "hover:border-primary/40 hover:bg-accent/40 focus-visible:ring-[3px] focus-visible:ring-ring disabled:opacity-60",
        )}
      >
        <IconTile className={cn(tone !== "ok" && "bg-muted text-muted-foreground")}>
          {app.scanning ? <LoaderCircleIcon className="animate-spin" /> : <SmartphoneIcon />}
        </IconTile>
        <span className="flex min-w-0 flex-1 flex-col gap-1">
          <span className="truncate font-semibold">{title}</span>
          <span className="flex min-w-0 items-center gap-2 text-xs text-muted-foreground">
            <span className={cn("size-1.5 shrink-0 rounded-full", DOT[tone])} />
            <span className={cn("truncate", tone === "ok" && "font-mono text-[11px]")}>
              {detail}
            </span>
          </span>
        </span>
        <ChevronsUpDownIcon className="size-4 shrink-0 text-muted-foreground" />
      </button>
      <DeviceDialog app={app} open={open} onOpenChange={setOpen} />
    </Step>
  );
}

function DeviceDialog({
  app,
  open,
  onOpenChange,
}: {
  app: Installer;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const empty = !app.scanning && app.devices.length === 0;
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-[460px]">
        <DialogHeader>
          <DialogTitle>目标设备</DialogTitle>
          <DialogDescription>设备插拔或授权后会自动刷新。</DialogDescription>
        </DialogHeader>

        <div className="-mx-1 flex max-h-[300px] flex-col gap-1.5 overflow-y-auto px-1">
          {app.deviceError && (
            <Notice icon={<TriangleAlertIcon />} tone="error">
              {app.deviceError}
            </Notice>
          )}
          {empty && !app.deviceError && (
            <Notice icon={<SmartphoneIcon />}>
              未发现设备。请用 USB 连接 Android 设备，并在开发者选项中启用 USB 调试。
            </Notice>
          )}
          {app.devices.map((device) => {
            const selected = app.selectedDevice?.serial === device.serial;
            return (
              <button
                key={device.serial}
                type="button"
                disabled={!device.ready || app.busy}
                onClick={() => {
                  app.selectDevice(device.serial);
                  onOpenChange(false);
                }}
                className={cn(
                  "flex items-center gap-3 rounded-lg border p-3 text-left transition-colors outline-none focus-visible:ring-[3px] focus-visible:ring-ring",
                  selected
                    ? "border-primary/50 bg-accent"
                    : "bg-card hover:bg-accent/50 disabled:opacity-55",
                )}
              >
                <IconTile
                  className={cn("size-9", !device.ready && "bg-muted text-muted-foreground")}
                >
                  <SmartphoneIcon />
                </IconTile>
                <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span className="truncate font-medium">{device.name}</span>
                  <span
                    className={cn(
                      "truncate text-xs text-muted-foreground",
                      device.ready ? "font-mono text-[11px]" : "text-warning",
                    )}
                  >
                    {device.statusLabel}
                  </span>
                </span>
                {selected && <CheckIcon className="size-4 text-primary" />}
              </button>
            );
          })}
        </div>

        <div className="flex justify-end">
          <Button variant="outline" size="sm" disabled={app.scanning} onClick={() => app.scan()}>
            <RefreshCwIcon className={cn(app.scanning && "animate-spin")} />
            {app.scanning ? "正在刷新…" : "刷新设备"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function Notice({
  icon,
  tone,
  children,
}: {
  icon: ReactNode;
  tone?: "error";
  children: ReactNode;
}) {
  return (
    <div
      className={cn(
        "flex items-start gap-3 rounded-lg border bg-muted/50 p-3 text-[13px] leading-relaxed text-muted-foreground [&>svg]:mt-0.5 [&>svg]:size-4 [&>svg]:shrink-0",
        tone === "error" && "border-destructive/30 bg-destructive/5 text-destructive",
      )}
    >
      {icon}
      <span className="min-w-0 break-words">{children}</span>
    </div>
  );
}
