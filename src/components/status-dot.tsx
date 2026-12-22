import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import type { Level } from "@/api";

export type DotState = Level | "loading";

const color: Record<DotState, string> = {
  ok: "bg-emerald-500",
  warn: "bg-amber-500",
  fail: "bg-red-500",
  skip: "bg-muted-foreground/30",
  loading: "bg-muted-foreground/50",
};

/** Small status light. Pings once when it turns green or red, pulses while loading. */
export function StatusDot({ state, className }: { state: DotState; className?: string }) {
  const prev = useRef(state);
  const [ping, setPing] = useState(0);
  useEffect(() => {
    if (prev.current !== state && (state === "ok" || state === "fail")) setPing((n) => n + 1);
    prev.current = state;
  }, [state]);

  return (
    <span className={cn("relative inline-flex size-2 shrink-0", className)}>
      {ping > 0 && <span key={ping} className={cn("absolute inset-0 rounded-full animate-status-ping", color[state])} />}
      <span
        className={cn("relative inline-flex size-full rounded-full transition-colors duration-300", color[state], state === "loading" && "animate-pulse")}
      />
    </span>
  );
}
