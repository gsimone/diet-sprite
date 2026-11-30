import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";

// the prompt is a page of the docs: one text for the site and for the repository
import prompt from "../../../docs/agent-prompt.md?raw";

interface AgentPromptProps {
  isOpen: boolean;
  onClose: () => void;
}

/** Puts a text on the clipboard, also where the clipboard API is not there. */
async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();

    const done = document.execCommand("copy");
    area.remove();

    return done;
  }
}

/**
 * A prompt to give to a coding agent: how to pick a technique for each sprite of a project,
 * add it, and check that nothing looks different.
 */
export function AgentPrompt({ isOpen, onClose }: AgentPromptProps) {
  const [copied, setCopied] = useState<boolean | null>(null);
  const timeout = useRef<number>();

  // the button says "Copy prompt" again every time the panel opens
  useEffect(() => {
    if (isOpen) setCopied(null);

    return () => window.clearTimeout(timeout.current);
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) return;

    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);

    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen, onClose]);

  const onCopy = async () => {
    setCopied(await copy(prompt));
    window.clearTimeout(timeout.current);
    timeout.current = window.setTimeout(() => setCopied(null), 2500);
  };

  return (
    <AnimatePresence>
      {isOpen && (
        <>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 bg-black/80 z-100"
            onClick={onClose}
          />

          <motion.div
            initial={{ x: -700 }}
            animate={{ x: 0 }}
            exit={{ x: -700 }}
            transition={{ type: "spring", damping: 30, stiffness: 300 }}
            className="fixed left-0 top-0 bottom-0 w-[700px] max-w-full bg-[#0C1116] border-r border-[#30363d] shadow-2xl z-101 overflow-hidden flex flex-col text-white"
            role="dialog"
            aria-label="A prompt for your coding agent"
          >
            <div className="flex justify-between items-start gap-6 px-6 pt-5 pb-4 shrink-0">
              <div>
                <div className="text-[11px] uppercase tracking-[0.14em] font-bold text-[rgb(255,26,125)]">
                  For your agent
                </div>
                <p className="mt-2 text-xs leading-relaxed opacity-60 max-w-[46ch]">
                  Paste this into your coding agent, in your project. It finds
                  the sprites you draw, measures what each would save, picks a
                  technique for each one, adds it and checks that nothing looks
                  different.
                </p>
              </div>

              <div className="flex items-center gap-4 shrink-0">
                <button
                  onClick={onCopy}
                  className="px-3 py-1.5 text-sm rounded border border-[rgb(255,26,125)] text-[rgb(255,26,125)] hover:bg-[rgb(255,26,125)] hover:text-white transition-colors cursor-pointer whitespace-nowrap"
                >
                  {copied === null
                    ? "Copy prompt"
                    : copied
                    ? "Copied"
                    : "Select it below"}
                </button>
                <button
                  onClick={onClose}
                  aria-label="Close"
                  className="text-sm leading-none cursor-pointer opacity-50 hover:opacity-100 transition-opacity"
                >
                  ✕
                </button>
              </div>
            </div>

            <div
              className="overflow-y-auto flex-1 px-6 pb-6 code-scroll"
              style={{
                scrollbarWidth: "thin",
                scrollbarColor: "rgb(255,26,125) #0d1117",
              }}
            >
              <pre className="m-0 font-mono text-[11px] leading-relaxed whitespace-pre-wrap break-words opacity-80 select-text">
                {prompt}
              </pre>
            </div>
          </motion.div>
        </>
      )}
    </AnimatePresence>
  );
}
