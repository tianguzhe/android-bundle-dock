import type { ReactNode } from "react";
import { FileUpIcon, LoaderCircleIcon, PackageIcon } from "lucide-react";

import { IconTile, Step } from "@/components/step";
import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { cn } from "@/lib/utils";

export function BundleStep({ app }: { app: Installer }) {
  const { bundle, editable } = app;
  const inspecting = app.progress.stage === "inspecting";
  const dragging = app.dragTarget === "bundle";

  return (
    <Step number={1} title="应用包" done={!!bundle}>
      {bundle ? (
        <div
          className={cn(
            "group flex items-center gap-3 rounded-xl border bg-card p-3 shadow-xs transition-colors",
            dragging && "border-primary bg-accent ring-4 ring-primary/10",
          )}
        >
          <IconTile>
            <PackageIcon />
          </IconTile>
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <Hint content={bundle.path}>
              <span className="truncate font-semibold">{bundle.name}</span>
            </Hint>
            <div className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
              {bundle.package && (
                <span className="min-w-0 truncate font-mono text-[11px]">{bundle.package}</span>
              )}
              {bundle.version && <Chip>{bundle.version}</Chip>}
              <Chip>{bundle.sizeLabel}</Chip>
            </div>
          </div>
          <Button
            variant="outline"
            size="xs"
            disabled={!editable}
            onClick={() => app.pickFile("bundle")}
          >
            更换
          </Button>
        </div>
      ) : (
        <button
          type="button"
          disabled={!editable}
          onClick={() => app.pickFile("bundle")}
          className={cn(
            "group flex h-[108px] flex-col items-center justify-center gap-2 rounded-xl border-[1.5px] border-dashed border-input bg-card/50 text-center transition-all outline-none",
            "hover:border-primary/60 hover:bg-accent/60 focus-visible:ring-[3px] focus-visible:ring-ring disabled:opacity-60",
            dragging && "scale-[1.01] border-primary bg-accent ring-4 ring-primary/10",
          )}
        >
          <span className="flex size-9 items-center justify-center rounded-full bg-primary/10 text-primary transition-transform group-hover:-translate-y-0.5">
            {inspecting ? (
              <LoaderCircleIcon className="size-[18px] animate-spin" />
            ) : (
              <FileUpIcon className="size-[18px]" />
            )}
          </span>
          <span className="flex flex-col gap-0.5">
            <span className="font-medium">
              {inspecting ? "正在读取 AAB…" : dragging ? "松开以载入" : "拖入 .aab 文件"}
            </span>
            {!inspecting && <span className="text-xs text-muted-foreground">或点击选择文件</span>}
          </span>
        </button>
      )}
    </Step>
  );
}

function Chip({ children }: { children: ReactNode }) {
  return (
    <span className="max-w-24 shrink-0 truncate rounded-[5px] bg-muted px-1.5 py-px text-[11px] font-medium tabular-nums">
      {children}
    </span>
  );
}
