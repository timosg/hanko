/**
 * Wordmark: a vermilion hanko (判子, the Japanese name seal used to sign as yourself),
 * which is what this app puts on every commit, per folder.
 */
export function Brand() {
  return (
    <span className="pointer-events-none flex min-w-0 items-center gap-2" aria-label="hanko">
      <span
        aria-hidden
        className="flex size-6 shrink-0 -rotate-6 items-center justify-center rounded-md bg-seal text-[0.85rem] leading-none font-bold text-white shadow-sm ring-1 ring-white/25 ring-inset"
      >
        判
      </span>
      <span aria-hidden className="flex min-w-0 items-baseline gap-1.5">
        <span className="text-sm font-semibold tracking-tight">hanko</span>
        <span className="truncate text-[0.77rem] text-muted-foreground">はんこ</span>
      </span>
    </span>
  );
}
