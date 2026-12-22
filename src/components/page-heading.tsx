import { useState } from "react";
import { RefreshCwIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

/** Reload button that spins until the reload has finished. */
export function RefreshButton({ onRefresh, label = "Neu laden", busy: busyProp }: { onRefresh: () => Promise<unknown>; label?: string; busy?: boolean }) {
  const [own, setOwn] = useState(false);
  const busy = own || !!busyProp;
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={label}
            disabled={busy}
            onClick={async () => {
              setOwn(true);
              try {
                await onRefresh();
              } finally {
                setOwn(false);
              }
            }}
          />
        }
      >
        <RefreshCwIcon className={cn(busy && "animate-spin")} />
      </TooltipTrigger>
      <TooltipContent side="bottom">{label}</TooltipContent>
    </Tooltip>
  );
}
