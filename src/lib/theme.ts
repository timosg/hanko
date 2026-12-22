import { useSyncExternalStore } from "react";

const query = () => window.matchMedia("(prefers-color-scheme: dark)");

/** Mirrors the macOS appearance onto the `.dark` class shadcn uses. */
export function syncSystemTheme() {
  const apply = () => document.documentElement.classList.toggle("dark", query().matches);
  apply();
  query().addEventListener("change", apply);
}

export function useIsDark() {
  return useSyncExternalStore(
    (cb) => {
      const q = query();
      q.addEventListener("change", cb);
      return () => q.removeEventListener("change", cb);
    },
    () => query().matches,
  );
}
