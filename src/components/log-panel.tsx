import {
  ArrowDownToLineIcon,
  CopyIcon,
  DownloadIcon,
  SquareTerminalIcon,
  Trash2Icon,
} from "lucide-react";
import { type ReactNode, useLayoutEffect, useRef } from "react";

import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { isErrorLine } from "@/lib/status";
import { cn } from "@/lib/utils";

/** Distance from the bottom (px) within which new lines keep the view pinned. */
const PIN_THRESHOLD = 48;

export function LogPanel({ app }: { app: Installer }) {
  const { logs } = app;
  const viewport = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const hasLogs = logs.length > 0;

  // Follow new output only while the user is already at the bottom, so
  // scrolling up to read earlier lines is not interrupted.
  useLayoutEffect(() => {
    const element = viewport.current;
    if (element && pinned.current) element.scrollTop = element.scrollHeight;
  }, [logs]);

  const scrollToEnd = () => {
    const element = viewport.current;
    if (!element) return;
    pinned.current = true;
    element.scrollTo({ top: element.scrollHeight, behavior: "smooth" });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border bg-card shadow-sm">
      <div className="flex h-11 shrink-0 items-center gap-2 border-b px-4">
        <SquareTerminalIcon className="size-4 text-muted-foreground" />
        <span className="font-semibold">日志</span>
        {hasLogs && (
          <span className="rounded-full bg-muted px-1.5 text-[11px] font-medium text-muted-foreground tabular-nums">
            {logs.length}
          </span>
        )}
        <div className="ml-auto flex items-center gap-0.5">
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
        </div>
      </div>

      <div
        ref={viewport}
        data-allow-context-menu
        onScroll={(event) => {
          const element = event.currentTarget;
          pinned.current =
            element.scrollHeight - element.scrollTop - element.clientHeight < PIN_THRESHOLD;
        }}
        className="min-h-0 flex-1 overflow-auto bg-console font-mono text-xs leading-[1.7] text-console-foreground select-text"
      >
        {hasLogs ? (
          <div className="px-4 py-3">
            {logs.map((line, index) => (
              <div
                // Lines are append-only, so the index is a stable identity.
                key={index}
                className={cn(
                  "flex gap-3 whitespace-pre-wrap break-all",
                  isErrorLine(line) && "text-red-400",
                )}
              >
                <span className="w-6 shrink-0 text-right text-console-foreground/30 tabular-nums select-none">
                  {index + 1}
                </span>
                <span className="min-w-0">{line}</span>
              </div>
            ))}
          </div>
        ) : (
          <div className="flex h-full flex-col items-center justify-center gap-3 font-sans text-console-foreground/45 select-none">
            <SquareTerminalIcon className="size-8 stroke-[1.25]" />
            <span className="text-[13px]">开始安装后，这里会实时显示日志</span>
          </div>
        )}
      </div>
    </div>
  );
}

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
