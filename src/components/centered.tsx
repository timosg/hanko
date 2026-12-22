import type { ReactNode } from "react";
import { motion } from "motion/react";
import { cn } from "@/lib/utils";

/**
 * Page body centered in the scroll viewport, both ways. When the content outgrows the
 * viewport it starts at the top and scrolls; when its height changes it glides to the new center.
 */
export function Centered({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <div className="flex min-h-full flex-col justify-center">
      <motion.div layout="position" transition={{ type: "spring", stiffness: 380, damping: 40 }} className={cn("mx-auto w-full p-5", className)}>
        {children}
      </motion.div>
    </div>
  );
}
