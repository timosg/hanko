import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

export function Section({ title, actions, children, className }: { title?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={cn("flex flex-col gap-2", className)}>
      {(title || actions) && (
        <div className="flex min-h-7 flex-wrap items-center gap-x-2 gap-y-1">
          {title && <h2 className="flex min-w-0 items-center gap-2 font-serif text-[1.05rem] font-semibold [overflow-wrap:anywhere]">{title}</h2>}
          <div className="ml-auto flex items-center gap-1">{actions}</div>
        </div>
      )}
      {children}
    </section>
  );
}

export function Muted({ children, className }: { children: ReactNode; className?: string }) {
  return <p className={cn("text-[0.85rem] leading-relaxed text-muted-foreground", className)}>{children}</p>;
}

export function Mono({ children }: { children: ReactNode }) {
  return <code className="rounded bg-muted px-1 py-px font-mono text-[0.81rem] text-foreground">{children}</code>;
}
