import {
  CheckIcon,
  ChevronsUpDownIcon,
  LoaderCircleIcon,
  RefreshCwIcon,
  SmartphoneIcon,
  TriangleAlertIcon,
} from "lucide-react";
import { type ReactNode, useState } from "react";

import { IconTile } from "@/components/step";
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
import { cn } from "@/lib/utils";

type Tone = "ok" | "warn" | "error" | "idle";

const DOT: Record<Tone, string> = {
  ok: "bg-primary",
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

/** Compact target-device switcher shown in the title bar. */
export function DevicePicker({ app }: { app: Installer }) {
  const [open, setOpen] = useState(false);
  const { title, detail, tone } = describe(app);
  const others = app.devices.length - (app.selectedDevice ? 1 : 0);

  return (
    <>
      <Hint content={others > 0 ? `${detail}（另有 ${others} 台设备）` : detail}>
        <button
          type="button"
          disabled={app.busy}
          onClick={() => setOpen(true)}
          className={cn(
            "flex h-8 max-w-64 min-w-0 items-center gap-2 rounded-full border bg-card pr-2.5 pl-3 text-small font-medium transition-colors outline-none",
            "hover:bg-secondary focus-visible:ring-[3px] focus-visible:ring-ring disabled:opacity-60",
          )}
        >
          {app.scanning ? (
            <LoaderCircleIcon className="size-3.5 shrink-0 animate-spin text-muted-foreground" />
          ) : (
            <SmartphoneIcon
              className={cn(
                "size-3.5 shrink-0",
                tone === "ok" ? "text-foreground" : "text-muted-foreground",
              )}
            />
          )}
          <span className="truncate font-medium">{title}</span>
          <span className={cn("size-1.5 shrink-0 rounded-full", DOT[tone])} />
          <ChevronsUpDownIcon className="size-3.5 shrink-0 text-muted-foreground" />
        </button>
      </Hint>
      <DeviceDialog app={app} open={open} onOpenChange={setOpen} />
    </>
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
                    ? "border-accent-ink bg-accent"
                    : "bg-card hover:bg-secondary disabled:opacity-55",
                )}
              >
                <IconTile
                  className={cn("size-9", !device.ready && "bg-muted bg-none text-muted-foreground")}
                >
                  <SmartphoneIcon />
                </IconTile>
                <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span className="truncate font-medium">{device.name}</span>
                  <span
                    className={cn(
                      "truncate text-small text-muted-foreground",
                      device.ready ? "font-mono" : "text-warning",
                    )}
                  >
                    {device.statusLabel}
                  </span>
                </span>
                {selected && <CheckIcon className="size-4 text-accent-ink" />}
              </button>
            );
          })}
        </div>

        <div className="flex justify-end">
          <Button
            variant="outline"
            size="sm"
            disabled={app.scanning || app.busy}
            onClick={() => app.scan()}
          >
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
        "flex items-start gap-3 rounded-lg border bg-secondary/60 p-3 text-body text-muted-foreground [&>svg]:mt-0.5 [&>svg]:size-4 [&>svg]:shrink-0",
        tone === "error" && "border-destructive/30 bg-destructive/5 text-destructive",
      )}
    >
      {icon}
      <span className="min-w-0 break-words">{children}</span>
    </div>
  );
}
