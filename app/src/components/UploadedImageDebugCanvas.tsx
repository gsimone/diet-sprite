import {
  ReactNode,
  createContext,
  useContext,
  useEffect,
  useState,
} from "react";
import { PolygonGenerator } from "diet-sprite";
import { AnimatePresence, motion } from "framer-motion";
import { guessAtlasGrid } from "../utils";
import { DebugCanvas } from "./DebugCanvas";
import { Explainer } from "./Explainer";
import { explainerOf } from "../explainers";
import { NumberSlider } from "./NumberSlider";
import { DEFAULT_FPS } from "../constants";
import {
  COVERS,
  DEFAULT_SETTINGS,
  DemoSettings,
  FILTERS,
  SHAPES,
  availableCuts,
  normalize,
} from "../settings";

export const CONTROL_WIDTH = 220;

const VERTICES_OPTIONS = Array.from({ length: 10 }, (_, i) => i + 3);
const QUADS_OPTIONS = Array.from({ length: 16 }, (_, i) => i + 1);
const THRESHOLD_OPTIONS = Array.from({ length: 100 }, (_, i) => i);
const PADDING_OPTIONS = Array.from({ length: 9 }, (_, i) => i);
const GRID_OPTIONS = Array.from({ length: 64 }, (_, i) => i + 1);

interface UploadedImageDebugCanvasWithControlsProps {
  uploadedImage: string;
  /** The settings to start from. Without them the grid of the image is guessed. */
  initialSettings?: DemoSettings;
  onClearImage: () => void;
  onPolygonGenerated: (
    polygon: PolygonGenerator | null,
    settings: DemoSettings
  ) => void;
}

/** Tells the layout which explainer the pointer is on, by its key in explainers.ts. */
const ExplainContext = createContext<(key: string | null) => void>(() => {});

/**
 * The handlers of what has an explainer: it shows when the pointer or the focus comes on it,
 * and stays until they come on something else that has one. Nothing is done when they leave,
 * so the explainer does not change in the gaps between the options of a row.
 */
function explainHandlers(
  explain: (key: string | null) => void,
  key: string | undefined
) {
  if (!key) return {};

  return {
    onMouseEnter: () => explain(key),
    onFocus: () => explain(key),
  };
}

/** A row of the controls: what it sets, then the control. */
export function Row({
  label,
  explain,
  children,
}: {
  label: string;
  /**
   * The key of what explains the row, which shows when the pointer comes on its label or its
   * control: the setting of the row, or the option that it has now
   */
  explain?: string;
  children: ReactNode;
}) {
  const handlers = explainHandlers(useContext(ExplainContext), explain);

  return (
    <>
      <span className="text-right text-sm opacity-30" {...handlers}>
        {label}
      </span>
      {explain ? <div {...handlers}>{children}</div> : children}
    </>
  );
}

/** One of a few named values, written out so that all of them are in sight. */
export function Choice<T extends string | boolean>({
  value,
  options,
  onChange,
  explain,
}: {
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  /** What the keys of the explainers of the options start with: "cuts" for "cuts.shared" */
  explain?: string;
}) {
  const setExplained = useContext(ExplainContext);

  return (
    <div
      className="flex gap-3 text-sm justify-center whitespace-nowrap"
      style={{ width: CONTROL_WIDTH }}
    >
      {options.map((option) => (
        <button
          key={String(option.value)}
          type="button"
          aria-pressed={value === option.value}
          className={
            value === option.value
              ? "text-[rgb(255,26,125)] font-bold"
              : "opacity-30 hover:opacity-100 transition-opacity cursor-pointer"
          }
          onClick={() => onChange(option.value)}
          {...explainHandlers(
            setExplained,
            explain && `${explain}.${option.value}`
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

/** What the lines and the tint of a canvas are. */
export function Legend() {
  return (
    <AnimatePresence>
      <motion.div
        className="absolute top-[100px] left-1/2 -translate-x-1/2 text-xs text-white flex gap-3 whitespace-nowrap"
        initial={{ opacity: 0, y: -20 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: -20 }}
      >
        <div className="flex items-center gap-2 ">
          <div className="rounded-full w-3 h-3 border border-white/20 border-dashed"></div>
          <span>Original area</span>
        </div>

        <div className="flex items-center gap-2">
          <div className="rounded-full w-3 h-3 border border-[rgb(255,26,125)]"></div>
          <span>
            <strong>diet</strong>sprite area
          </span>
        </div>

        <div className="flex items-center gap-2">
          <div className="rounded-full w-3 h-3 bg-[rgb(255,26,125)]/25"></div>
          <span>Drawn, but empty</span>
        </div>
      </motion.div>
    </AnimatePresence>
  );
}

/**
 * A canvas with its controls on its left, and the legend over it. The canvas is in the middle
 * of the window when the controls fit beside it, and moves right to make room when they don't.
 */
export function EditorLayout({
  controls,
  resting,
  children,
}: {
  controls: ReactNode;
  /** The key of the explainer that shows while the pointer is on nothing */
  resting: string;
  children: ReactNode;
}) {
  const [hovered, setHovered] = useState<string | null>(null);
  const explainer = explainerOf(hovered) ?? explainerOf(resting);

  return (
    <ExplainContext.Provider value={setHovered}>
      <div
        className="grid items-center w-full h-full"
        // the first column is never narrower than the controls, the last one gives way first
        style={{
          gridTemplateColumns: "minmax(max-content, 1fr) 512px minmax(0, 1fr)",
        }}
      >
        <div
          className="justify-self-end mr-8 w-[24rem] grid gap-x-4 gap-y-3 text-white items-center"
          style={{ gridTemplateColumns: `1fr ${CONTROL_WIDTH}px` }}
          // back to the variant that is shown when the pointer leaves the controls, unless it
          // is dragging a slider
          onMouseLeave={(event) => event.buttons === 0 && setHovered(null)}
        >
          {controls}
        </div>
        <div className="relative h-full flex items-center">
          <Legend />
          <div className="w-[512px] h-[512px] relative">{children}</div>
        </div>
        {/* what the option under the pointer is for, or else the variant that is shown */}
        <div className="hidden xl:block ml-8 w-[280px]" aria-live="polite">
          {explainer && <Explainer explainer={explainer} />}
        </div>
      </div>
    </ExplainContext.Provider>
  );
}

/**
 * What explains the geometry that the settings make: what is most particular about it, which
 * is how it covers a flipbook, then where its quads are cut, then its shape.
 */
function restingExplainer(settings: DemoSettings) {
  if (settings.covers !== "frame") return `covers.${settings.covers}`;

  if (
    settings.shape !== "polygon" &&
    (settings.cuts === "grid" || settings.cuts === "shared")
  ) {
    return `cuts.${settings.cuts}`;
  }

  return `shape.${settings.shape}`;
}

const ON_OFF = [
  { value: true, label: "On" },
  { value: false, label: "Off" },
] as const;

export function UploadedImageDebugCanvasWithControls({
  uploadedImage,
  initialSettings,
  onClearImage: _onClearImage,
  onPolygonGenerated,
}: UploadedImageDebugCanvasWithControlsProps) {
  const [isDetecting, setIsDetecting] = useState(!initialSettings);
  const [settings, setSettings] = useState<DemoSettings>(
    initialSettings ?? { ...DEFAULT_SETTINGS, gridSize: 64 }
  );

  const update = (change: Partial<DemoSettings>) =>
    setSettings((current) => ({ ...current, ...change }));

  // Start from the given settings, or guess the grid of an image that comes without any
  useEffect(() => {
    if (initialSettings) {
      setSettings(initialSettings);
      setIsDetecting(false);
      return;
    }

    setIsDetecting(true);

    const image = new Image();
    image.src = uploadedImage;
    image.onload = () => {
      const result = guessAtlasGrid(image, { detectGutters: false });
      let gridSize = 1;

      if (result.confidence >= 0.5 && result.tileWidth && result.tileHeight) {
        const cols = Math.round(image.width / result.tileWidth);
        const rows = Math.round(image.height / result.tileHeight);
        gridSize = cols * rows;
      }

      setSettings({ ...DEFAULT_SETTINGS, gridSize });

      requestAnimationFrame(() => {
        setIsDetecting(false);
      });
    };
  }, [uploadedImage, initialSettings]);

  if (isDetecting) {
    return (
      <div className="flex flex-col items-center gap-4 relative">
        <div className="flex items-center gap-4">
          <div className="w-[512px] h-[512px] flex items-center justify-center">
            <div className="flex flex-col items-center gap-4 text-white">
              <div className="w-12 h-12 border-4 border-[rgb(255,26,125)] border-t-transparent rounded-full animate-spin"></div>
            </div>
          </div>
        </div>
      </div>
    );
  }

  // what the canvas draws: the settings without the ones that can't apply
  const shown = normalize(settings);
  const isFlipbook = settings.gridSize > 1;

  return (
    <EditorLayout
      resting={restingExplainer(shown)}
      controls={
        <>
          <Row label="Geometry" explain={`shape.${settings.shape}`}>
            <Choice
              value={settings.shape}
              options={SHAPES}
              explain="shape"
              onChange={(shape) => update({ shape })}
            />
          </Row>

          {settings.shape === "polygon" ? (
            <>
              <Row label="Vertices" explain="vertices">
                <NumberSlider
                  key="vertices"
                  value={settings.vertices}
                  onChange={(vertices) => update({ vertices })}
                  options={VERTICES_OPTIONS}
                  width={CONTROL_WIDTH}
                />
              </Row>
              <Row
                label="Stay inside"
                explain={`stayInside.${settings.stayInside}`}
              >
                <Choice
                  value={settings.stayInside}
                  options={ON_OFF}
                  explain="stayInside"
                  onChange={(stayInside) => update({ stayInside })}
                />
              </Row>
            </>
          ) : (
            <>
              <Row label="Quads" explain="quads">
                <NumberSlider
                  key="quads"
                  value={settings.quads}
                  onChange={(quads) => update({ quads })}
                  options={QUADS_OPTIONS}
                  width={CONTROL_WIDTH}
                />
              </Row>
              <Row label="Cuts" explain={`cuts.${shown.cuts}`}>
                <Choice
                  value={shown.cuts}
                  options={availableCuts(settings)}
                  explain="cuts"
                  onChange={(cuts) => update({ cuts })}
                />
              </Row>
            </>
          )}

          <div className="col-span-2 h-2" />

          <Row label="Solid by" explain={`filter.${settings.filter}`}>
            <Choice
              value={settings.filter}
              options={FILTERS}
              explain="filter"
              onChange={(filter) => update({ filter })}
            />
          </Row>
          <Row label="Threshold" explain="threshold">
            <NumberSlider
              value={Math.round(settings.threshold * 100)}
              onChange={(value) => update({ threshold: value / 100 })}
              options={THRESHOLD_OPTIONS}
              itemWidth={20}
              width={CONTROL_WIDTH}
            />
          </Row>
          <Row label="Padding" explain="padding">
            <NumberSlider
              value={settings.padding}
              onChange={(padding) => update({ padding })}
              options={PADDING_OPTIONS}
              width={CONTROL_WIDTH}
            />
          </Row>

          <div className="col-span-2 h-2" />

          <Row label="Grid size" explain="gridSize">
            <NumberSlider
              value={Math.round(Math.sqrt(settings.gridSize))}
              onChange={(side) => update({ gridSize: side * side })}
              options={GRID_OPTIONS}
              itemWidth={25}
              width={CONTROL_WIDTH}
            />
          </Row>
          {isFlipbook && (
            <Row label="Covers" explain={`covers.${settings.covers}`}>
              <Choice
                value={settings.covers}
                options={COVERS}
                explain="covers"
                onChange={(covers) => update({ covers })}
              />
            </Row>
          )}
        </>
      }
    >
      <DebugCanvas
        settings={settings}
        imageSrc={uploadedImage}
        animate
        size={512}
        fps={DEFAULT_FPS}
        onPolygonGenerated={onPolygonGenerated}
        showBackgroundNumber={true}
      />
    </EditorLayout>
  );
}
