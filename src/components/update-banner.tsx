// Home screen: a newer hanko is there. The window only says so; installing happens in the terminal.
import { useState } from "react";
import { CheckIcon, CircleArrowUpIcon, CopyIcon } from "lucide-react";
import type { Update } from "@/api";
import { copyText } from "@/components/error-panel";
import { Mono } from "@/components/section";
import { Button } from "@/components/ui/button";

export function UpdateBanner({ update }: { update: Update }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    if (await copyText(update.homebrew ? "hanko upgrade" : update.url)) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    }
  };
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-2xl border bg-card px-4 py-3">
      <CircleArrowUpIcon className="size-4 shrink-0 text-seal" />
      <div className="flex min-w-60 flex-1 flex-col">
        <span className="text-xs font-medium">hanko {update.latest} is available</span>
        <span className="text-[0.82rem] text-muted-foreground [overflow-wrap:anywhere]">
          You have {update.current}.{" "}
          {update.homebrew ? (
            <>
              Run <Mono>hanko upgrade</Mono> in the terminal, then open this window again.
            </>
          ) : (
            <>
              This hanko was not installed with Homebrew. Release page: <Mono>{update.url}</Mono>
            </>
          )}
        </span>
      </div>
      <Button size="sm" variant="outline" onClick={copy}>
        {copied ? <CheckIcon className="text-emerald-500" /> : <CopyIcon />}
        {copied ? "Copied" : update.homebrew ? "Copy command" : "Copy link"}
      </Button>
    </div>
  );
}
