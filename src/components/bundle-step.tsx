import { FileUpIcon, LoaderCircleIcon, PackageIcon } from "lucide-react";

import { IconTile, Step } from "@/components/step";
import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { versionLabel } from "@/lib/status";
import { cn } from "@/lib/utils";

export function BundleStep({ app }: { app: Installer }) {
  const { bundle, editable } = app;
  const inspecting = app.progress.stage === "inspecting";
  const dragging = app.dragTarget === "bundle";

  return (
    <Step
      number={1}
      title="应用包"
      done={!!bundle}
      trailing={
        bundle && (
          <Button
            variant="ghost"
            size="xs"
            className="-mr-2 text-accent-ink"
            disabled={!editable}
            onClick={() => app.pickFile("bundle")}
          >
            更换
          </Button>
        )
      }
    >
      {bundle ? (
        <div
          className={cn(
            "-m-2 flex items-center gap-3.5 rounded-lg p-2 transition-colors",
            dragging && "bg-accent",
          )}
        >
          <IconTile>
            <PackageIcon />
          </IconTile>
          <div className="flex min-w-0 flex-1 flex-col">
            <Hint
              content={
                <>
                  <div className="font-medium">{bundle.name}</div>
                  <div className="opacity-70">{bundle.path}</div>
                </>
              }
            >
              <span className="truncate text-title font-semibold">
                {bundle.appName ?? bundle.name}
              </span>
            </Hint>
            <span className="truncate font-mono text-small text-muted-foreground select-text">
              {bundle.package ?? "未知包名"}
            </span>
            <span className="mt-1 flex items-baseline gap-2 text-small">
              <span className="font-mono select-text">{versionLabel(bundle) ?? "无版本号"}</span>
              <span className="text-muted-foreground">{bundle.sizeLabel}</span>
            </span>
          </div>
        </div>
      ) : (
        <button
          type="button"
          disabled={!editable}
          onClick={() => app.pickFile("bundle")}
          className={cn(
            "flex h-[120px] flex-col items-center justify-center gap-2.5 rounded-lg border-2 border-dashed border-border bg-muted transition-colors outline-none",
            "hover:border-accent-ink/60 hover:bg-accent/40 focus-visible:ring-[3px] focus-visible:ring-ring disabled:opacity-60",
            dragging && "border-accent-ink bg-accent",
          )}
        >
          <span className="flex size-10 items-center justify-center rounded-full bg-secondary text-secondary-foreground [&_svg]:size-5">
            {inspecting ? <LoaderCircleIcon className="animate-spin" /> : <FileUpIcon />}
          </span>
          <span className="flex flex-col items-center">
            <span className="text-body font-medium">
              {inspecting ? "正在读取 AAB…" : dragging ? "松开以载入" : "拖入 .aab 文件"}
            </span>
            {!inspecting && <span className="text-small text-muted-foreground">或点击选择</span>}
          </span>
        </button>
      )}
    </Step>
  );
}
