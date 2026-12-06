import { ArrowDownToLineIcon, CopyIcon, DownloadIcon, SquareTerminalIcon, Trash2Icon } from "lucide-react";
import { type ReactNode, memo, useLayoutEffect, useRef } from "react";

import { PaneHeader } from "@/components/panel-tabs";
import { IconTile } from "@/components/step";
import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { LOG_BLOCK_SIZE } from "@/lib/log-buffer";
import { isErrorLine } from "@/lib/status";
import { cn } from "@/lib/utils";

/** Distance from the bottom (px) within which new lines keep the view pinned. */
const PIN_THRESHOLD = 48;

export function LogPanel({
  app,
  tabs,
  active,
}: {
  app: Installer;
  tabs: ReactNode;
  active: boolean;
}) {
  const { logs } = app;
  const viewport = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const hasLogs = logs.length > 0;

  // Follow new output only while the user is already at the bottom, so
  // scrolling up to read earlier lines is not interrupted.
  useLayoutEffect(() => {
    const element = viewport.current;
    if (active && element && pinned.current) element.scrollTop = element.scrollHeight;
  }, [logs, active]);

  const scrollToEnd = () => {
    const element = viewport.current;
    if (!element) return;
    pinned.current = true;
    element.scrollTo({ top: element.scrollHeight, behavior: "smooth" });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PaneHeader
        tabs={tabs}
        actions={
          <span className="-mr-2 flex items-center gap-0.5">
            <Action label="跳到最新" disabled={!hasLogs} onClick={scrollToEnd}>
              <ArrowDownToLineIcon />
            </Action>
            <Action label="复制日志" disabled={!hasLogs} onClick={app.copyLogs}>
              <CopyIcon />
            </Action>
            <Action
              label="导出日志"
              disabled={!hasLogs || app.filePending || app.settingsPending}
              onClick={app.exportLogs}
            >
              <DownloadIcon />
            </Action>
            <Action label="清空日志" disabled={!hasLogs || app.busy} onClick={app.clearLogs}>
              <Trash2Icon />
            </Action>
          </span>
        }
      />
      <div
        ref={viewport}
        data-allow-context-menu
        onScroll={(event) => {
          const element = event.currentTarget;
          pinned.current =
            element.scrollHeight - element.scrollTop - element.clientHeight < PIN_THRESHOLD;
        }}
        className="min-h-0 flex-1 overflow-auto bg-console font-mono text-small text-console-foreground select-text"
      >
        {hasLogs ? (
          <div className="py-3">
            {logs.blocks.map((lines, index) => (
              <LogBlock key={index} lines={lines} start={index * LOG_BLOCK_SIZE + 1} />
            ))}
          </div>
        ) : (
          <div className="flex h-full flex-col items-center justify-center gap-1 px-5 text-center font-sans select-none">
            <IconTile className="mb-2 size-12 [&_svg]:size-6">
              <SquareTerminalIcon />
            </IconTile>
            <span className="text-body font-medium text-foreground">还没有日志</span>
            <span className="text-small text-muted-foreground">
              {app.apkMode
                ? "开始安装后，adb 的输出会实时显示在这里"
                : "开始安装后，bundletool 和 adb 的输出会实时显示在这里"}
            </span>
          </div>
        )}
      </div>
    </div>
  );
}

// Completed blocks keep their identity as new lines arrive.
const LogBlock = memo(function LogBlock({
  lines,
  start,
}: {
  lines: readonly string[];
  start: number;
}) {
  return (
    <>
      {lines.map((line, index) => (
        <div
          key={index}
          className={cn(
            "flex gap-4 px-5 whitespace-pre-wrap break-all",
            isErrorLine(line) && "bg-destructive/8 text-destructive",
          )}
        >
          <span className="min-w-8 shrink-0 text-right text-muted-foreground/50 tabular-nums select-none">
            {start + index}
          </span>
          <span className="min-w-0">{line}</span>
        </div>
      ))}
    </>
  );
});

function Action({
  label,
  disabled,
  onClick,
  children,
}: {
  label: string;
  disabled: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Hint content={label}>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={label}
        disabled={disabled}
        onClick={onClick}
        className="text-muted-foreground hover:text-foreground"
      >
        {children}
      </Button>
    </Hint>
  );
}
