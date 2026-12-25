import { useCallback, useState } from "react";
import { toast } from "sonner";
import { errorText } from "@/api";
import { copyText, errorReport, parseError } from "@/components/error-panel";

/** Wraps an async backend call: busy flag + error toast. */
export function useAction() {
  const [busy, setBusy] = useState(false);
  const run = useCallback(async <T,>(fn: () => Promise<T>, errorTitle = "Something went wrong"): Promise<T | undefined> => {
    setBusy(true);
    try {
      return await fn();
    } catch (e) {
      const err = parseError(errorText(e), errorTitle);
      toast.error(err.title, {
        description: err.body + (err.details ? "\n(Copy to include the details)" : ""),
        action: { label: "Copy", onClick: () => void copyText(errorReport(err)) },
      });
      return undefined;
    } finally {
      setBusy(false);
    }
  }, []);
  return { busy, run };
}
