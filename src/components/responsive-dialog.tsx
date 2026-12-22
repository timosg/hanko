import { useEffect, useRef, type ReactNode } from "react";
import { AnimatePresence, motion, useDragControls, type PanInfo } from "motion/react";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

/** Escape belongs to an open alert dialog, select or menu first; only then does it close this dialog. */
const popupOpen = () => !!document.querySelector('[role="alertdialog"], [role="listbox"], [role="menu"]');

const enter = { type: "spring", stiffness: 520, damping: 40 } as const;
const sheetSpring = { type: "spring", stiffness: 420, damping: 40 } as const;

/**
 * Modal panel that opens centered over the page, or as a bottom sheet on small viewports
 * (below `sm`). It owns the scrim, Escape, drag-to-dismiss on the sheet and returning focus
 * to whatever opened it. Children lay out as a flex column: put a header first and a
 * `ScrollArea className="min-h-0 flex-1"` after it, and the panel grows with its content
 * up to the viewport, then scrolls.
 *
 * Render it inside a `relative` container; it fills that container. Make the content
 * behind it `inert` while `open`.
 */
export function ResponsiveDialog({
  open,
  onClose,
  label,
  className,
  children,
}: {
  open: boolean;
  onClose: () => void;
  /** Accessible name of the dialog. */
  label: string;
  className?: string;
  children: ReactNode;
}) {
  const desktop = useMediaQuery("(min-width: 640px)");
  const panelRef = useRef<HTMLElement>(null);
  const returnFocus = useRef<HTMLElement | null>(null);
  const drag = useDragControls();

  // Remember the opener at the moment the dialog opens, not when its content changes.
  const wasOpen = useRef(false);
  if (open && !wasOpen.current) returnFocus.current = document.activeElement as HTMLElement | null;
  wasOpen.current = open;

  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented && !popupOpen()) closeRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  const focusPanel = () => {
    const panel = panelRef.current;
    if (panel && !panel.contains(document.activeElement)) panel.focus({ preventScroll: true });
  };

  const onDragEnd = (_: unknown, info: PanInfo) => {
    if (info.offset.y > 120 || info.velocity.y > 600) onClose();
  };

  return (
    <AnimatePresence onExitComplete={() => returnFocus.current?.focus({ preventScroll: true })}>
      {open && (
        <motion.div
          key="scrim"
          aria-hidden
          className="absolute inset-0 z-20 bg-black/25 backdrop-blur-[2px] tauri:top-9 dark:bg-black/50"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.18 }}
          onClick={onClose}
        />
      )}
      {open &&
        (desktop ? (
          <div key="center" className="pointer-events-none absolute inset-0 z-30 flex items-center justify-center p-4 tauri:top-9 sm:p-8">
            <motion.section
              ref={panelRef}
              role="dialog"
              aria-modal="true"
              aria-label={label}
              tabIndex={-1}
              className={cn(
                "pointer-events-auto flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-2xl border bg-background shadow-2xl ring-1 ring-black/5 outline-none dark:ring-white/5",
                className,
              )}
              initial={{ opacity: 0, scale: 0.96, y: 12 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 8, transition: { duration: 0.15, ease: "easeIn" } }}
              transition={enter}
              onAnimationComplete={focusPanel}
            >
              {children}
            </motion.section>
          </div>
        ) : (
          <motion.section
            key="sheet"
            ref={panelRef}
            role="dialog"
            aria-modal="true"
            aria-label={label}
            tabIndex={-1}
            className={cn(
              "absolute inset-x-0 bottom-0 z-30 flex max-h-[calc(100%-2.5rem)] flex-col overflow-hidden rounded-t-2xl border-t bg-background pb-[env(safe-area-inset-bottom)] shadow-2xl outline-none",
              className,
            )}
            initial={{ y: "100%" }}
            animate={{ y: 0 }}
            exit={{ y: "100%" }}
            transition={sheetSpring}
            drag="y"
            dragListener={false}
            dragControls={drag}
            dragConstraints={{ top: 0, bottom: 0 }}
            dragElastic={{ top: 0, bottom: 0.9 }}
            onDragEnd={onDragEnd}
            onAnimationComplete={focusPanel}
          >
            {/* Grab handle: the only place that starts a drag, so the content still scrolls. */}
            <div className="flex shrink-0 cursor-grab touch-none justify-center pt-2 pb-1 active:cursor-grabbing" onPointerDown={(e) => drag.start(e)}>
              <span aria-hidden className="h-1 w-10 rounded-full bg-muted-foreground/30" />
            </div>
            {children}
          </motion.section>
        ))}
    </AnimatePresence>
  );
}
