import { cn } from "@/lib/utils";

export function CodeBlock({ label, children, className }: { label?: string; children: string; className?: string }) {
  return (
    <div className={cn("min-w-0", className)}>
      {label && <div className="mb-1 truncate font-mono text-[0.77rem] text-muted-foreground">{label}</div>}
      <pre className="overflow-x-auto rounded-lg border bg-muted/40 px-2.5 py-2 font-mono text-[0.85rem] leading-relaxed">{children}</pre>
    </div>
  );
}
