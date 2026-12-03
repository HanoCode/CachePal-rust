import * as TooltipPrimitive from "@radix-ui/react-tooltip";
import type { ReactElement, ReactNode } from "react";

/** 统一的应用内提示：替代原生 title，颜色全部取主题 token。 */
export function Hint({
  content,
  children,
  side = "top",
}: {
  content?: ReactNode;
  children: ReactElement;
  side?: "top" | "right" | "bottom" | "left";
}) {
  if (content === undefined || content === null || content === "") return children;

  return (
    <TooltipPrimitive.Provider delayDuration={300} skipDelayDuration={100}>
      <TooltipPrimitive.Root>
        <TooltipPrimitive.Trigger asChild>{children}</TooltipPrimitive.Trigger>
        <TooltipPrimitive.Portal>
          <TooltipPrimitive.Content
            side={side}
            sideOffset={8}
            collisionPadding={8}
            className="z-50 max-w-72 select-none rounded-lg bg-text px-2.5 py-1.5 text-xs font-medium text-surface shadow-card"
          >
            {content}
            <TooltipPrimitive.Arrow className="fill-text" width={10} height={5} />
          </TooltipPrimitive.Content>
        </TooltipPrimitive.Portal>
      </TooltipPrimitive.Root>
    </TooltipPrimitive.Provider>
  );
}
