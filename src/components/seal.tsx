import { cn } from "@/lib/utils";

/**
 * A folder's hanko: its first letter stamped in vermilion when its identity is live, a dashed
 * outline while it is not. Same tilt as the wordmark's seal.
 */
export function Seal({ name, live, size = "md", className }: { name: string; live: boolean; size?: "sm" | "md"; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "flex shrink-0 -rotate-6 items-center justify-center border-2 font-serif leading-none font-semibold uppercase",
        size === "md" ? "size-12 rounded-[0.65rem] text-[1.35rem]" : "size-8 rounded-[0.45rem] text-[0.95rem]",
        live ? "border-seal bg-seal text-white shadow-[0_1px_0_rgb(0_0_0/0.08)]" : "border-dashed border-seal/60 text-seal/80",
        className,
      )}
    >
      {name.slice(0, 1)}
    </span>
  );
}
