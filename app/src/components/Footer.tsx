import { cx } from "class-variance-authority";
import { PolygonGenerator } from "diet-sprite";

interface FooterProps {
  isDragActive: boolean;
  /** An example or an image is open, in place of the list of examples */
  isOpen: boolean;
  polygon: PolygonGenerator | null;
  onBackToExamples: () => void;
  onDownload: () => void;
  onShowCode: () => void;
  onShowAgentPrompt: () => void;
}

export function Footer({
  isDragActive,
  isOpen,
  polygon,
  onBackToExamples,
  onDownload,
  onShowCode,
  onShowAgentPrompt,
}: FooterProps) {
  return (
    <div
      id="footer"
      className={cx(
        "absolute bottom-[40px] left-[90px] right-[90px] transition-all duration-300 ease-in-out flex justify-between",
        isDragActive && "opacity-10"
      )}
    >
      <div className="text-white text-[11px]">@ggsimm</div>

      <div className="text-white text-[11px] flex gap-4 items-center z-10">
        {isOpen && (
          <span
            className="cursor-pointer hover:text-[rgb(255,26,125)] transition-colors"
            onClick={onBackToExamples}
          >
            ← Back to examples
          </span>
        )}
        {isOpen && polygon && (
          <>
            <span
              className="cursor-pointer hover:text-[rgb(255,26,125)] transition-colors"
              onClick={onShowCode}
            >
              [ Show Code ]
            </span>
            <span
              className="cursor-pointer hover:text-[rgb(255,26,125)] transition-colors"
              onClick={onDownload}
            >
              [ Download as GLTF ↓ ]
            </span>
          </>
        )}
        {!isOpen && (
          <span>
            Click on an example or drag and drop an image to generate.
          </span>
        )}
        <span
          className="cursor-pointer hover:text-[rgb(255,26,125)] transition-colors"
          onClick={(event) => {
            // not a click on the page behind, which opens the file picker
            event.stopPropagation();
            onShowAgentPrompt();
          }}
        >
          [ For your agent ]
        </span>
      </div>
    </div>
  );
}
