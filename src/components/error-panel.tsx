// A backend error shown in place: title, explanation, technical details folded away, and a
// button that copies all of it (for a colleague, an issue, a chat).
import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { CheckIcon, ChevronRightIcon, CircleAlertIcon, CopyIcon, XIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/** Same marker as `forge::DETAILS` in the backend. */
const DETAILS = "\n\n--- Details ---\n";

export type ParsedError = { title: string; body: string; details: string };

/** First line is the title, the rest up to the details marker the explanation. */
export function parseError(text: string, fallbackTitle = "Fehlgeschlagen"): ParsedError {
  // Only the first marker counts: what follows may quote another error with details of its own.
  const at = text.indexOf(DETAILS);
  const [message, details] = at < 0 ? [text, ""] : [text.slice(0, at), text.slice(at + DETAILS.length)];
  const [first, ...rest] = message.trim().split("\n");
  return rest.length ? { title: first, body: rest.join("\n").trim(), details: details.trim() } : { title: fallbackTitle, body: first, details: details.trim() };
}

/** Plain text of the whole error, for the clipboard. */
export function errorReport(e: ParsedError) {
  return [e.title, e.body, e.details && `Details:\n${e.details}`].filter(Boolean).join("\n\n");
}

export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

export function ErrorPanel({ error, onDismiss, className }: { error: ParsedError; onDismiss?: () => void; className?: string }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    if (await copyText(errorReport(error))) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    }
  };

  return (
    <motion.div
      role="alert"
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      className={cn("flex flex-col gap-2 rounded-xl border border-red-500/30 bg-red-500/[0.05] p-3 text-[0.85rem]", className)}
    >
      <div className="flex items-start gap-2">
        <CircleAlertIcon className="mt-[0.15em] size-4 shrink-0 text-red-600 dark:text-red-400" />
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="font-medium [overflow-wrap:anywhere] text-red-700 dark:text-red-300">{error.title}</p>
          {error.body && <p className="leading-relaxed whitespace-pre-line [overflow-wrap:anywhere] text-foreground/80">{error.body}</p>}
        </div>
        {onDismiss && (
          <Button size="icon-xs" variant="ghost" aria-label="Meldung schließen" className="-mt-0.5 -mr-1 text-muted-foreground" onClick={onDismiss}>
            <XIcon />
          </Button>
        )}
      </div>
      <div className="flex flex-wrap items-center gap-1 pl-6">
        <Button size="xs" variant="outline" onClick={copy}>
          {copied ? <CheckIcon className="text-emerald-500" /> : <CopyIcon />}
          {copied ? "Kopiert" : "Fehler kopieren"}
        </Button>
        {error.details && (
          <Button size="xs" variant="ghost" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
            <ChevronRightIcon className={cn("transition-transform", open && "rotate-90")} />
            Technische Details
          </Button>
        )}
      </div>
      <AnimatePresence initial={false}>
        {open && error.details && (
          <motion.pre
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            className="selectable ml-6 overflow-hidden rounded bg-muted px-2 py-1.5 font-mono text-[0.77rem] whitespace-pre-wrap [overflow-wrap:anywhere]"
          >
            {error.details}
          </motion.pre>
        )}
      </AnimatePresence>
    </motion.div>
  );
}
