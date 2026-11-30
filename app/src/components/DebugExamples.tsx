import { ReactNode, Suspense, lazy } from "react";
import { DebugCanvas } from "./DebugCanvas";
import { Explainer } from "./Explainer";
import { explainerOf } from "../explainers";
import { DEFAULT_SETTINGS, DemoSettings } from "../settings";

import smokeImage from "../../assets/smoke.png";
import cloudImage from "../../assets/cloud.png";
import explosionImage from "../../assets/explosion.png";
import splosImage from "../../assets/splos.png";
import impostorImage from "../../assets/impostor.png";

// three.js comes with it: loaded after the page, not with it
const ImpostorCanvas = lazy(() => import("./ImpostorCanvas"));

export type Example = {
  label: string;
  image: string;
  settings: DemoSettings;
  /** The key of what explains it, in explainers.ts */
  explain: string;
};

/** One example for each thing the library can do, each a starting point for the editor. */
const EXAMPLES: Example[] = [
  {
    label: "Polygon",
    explain: "shape.polygon",
    image: smokeImage,
    settings: { ...DEFAULT_SETTINGS, vertices: 6, threshold: 0.1 },
  },
  {
    label: "Stacked quads",
    explain: "shape.quads",
    image: impostorImage,
    settings: {
      ...DEFAULT_SETTINGS,
      shape: "quads",
      quads: 5,
      threshold: 0.5,
      gridSize: 256,
    },
  },
  {
    label: "Trapezoids",
    explain: "shape.trapezoids",
    image: cloudImage,
    settings: {
      ...DEFAULT_SETTINGS,
      shape: "trapezoids",
      quads: 4,
      threshold: 0.1,
    },
  },
  {
    label: "Same cuts in every frame",
    explain: "cuts.shared",
    image: impostorImage,
    settings: {
      ...DEFAULT_SETTINGS,
      shape: "trapezoids",
      quads: 5,
      cuts: "shared",
      threshold: 0.5,
      gridSize: 256,
    },
  },
  {
    label: "Covers the next frame",
    explain: "covers.next",
    image: splosImage,
    settings: {
      ...DEFAULT_SETTINGS,
      vertices: 6,
      threshold: 0.5,
      gridSize: 64,
      covers: "next",
    },
  },
  {
    label: "One for all frames",
    explain: "covers.all",
    image: explosionImage,
    settings: {
      ...DEFAULT_SETTINGS,
      vertices: 6,
      threshold: 0.1,
      gridSize: 25,
      covers: "all",
    },
  },
];

/**
 * Which side of its card an explainer shows on: the right, or the left for a card of the last
 * column, where the right is the border of the grid. There are 2 columns, and 3 from `lg` up.
 */
const SIDE = {
  right: "left-full ml-3",
  left: "right-full mr-3",
  rightFromLg: "lg:left-full lg:ml-3 lg:right-auto lg:mr-0",
  leftFromLg: "lg:right-full lg:mr-3 lg:left-auto lg:ml-0",
};

/** A card with what explains it, which shows beside it while the pointer is on it. */
function Card({
  explain,
  column,
  wide = false,
  children,
}: {
  explain: string;
  /** The place of the card in the list, which tells its column. None for a card on its own row */
  column?: number;
  wide?: boolean;
  children: ReactNode;
}) {
  const explainer = explainerOf(explain);
  const side =
    column === undefined
      ? SIDE.right
      : `${column % 2 === 1 ? SIDE.left : SIDE.right} ${
          column % 3 === 2 ? SIDE.leftFromLg : SIDE.rightFromLg
        }`;

  return (
    <div
      className={`group relative w-full min-w-[200px] ${
        wide ? "col-span-full" : ""
      }`}
      style={{ maxWidth: "max(200px, 30vh)" }}
    >
      {children}
      {explainer && (
        <div
          className={`absolute top-[14%] z-30 w-[250px] p-4 rounded-md border border-white/10 bg-[#0C1116]/95 pointer-events-none opacity-0 group-hover:opacity-100 transition-opacity duration-150 ${side}`}
        >
          <Explainer explainer={explainer} showTitle={false} />
        </div>
      )}
    </div>
  );
}

interface DebugExamplesProps {
  onExampleClick: (example: Example) => void;
  onImpostorClick: () => void;
}

export function DebugExamples({
  onExampleClick,
  onImpostorClick,
}: DebugExamplesProps) {
  return (
    <div className="relative grid grid-cols-2 lg:grid-cols-3 justify-items-center gap-x-8 gap-y-16 w-full max-w-[1200px] px-8">
      {EXAMPLES.map((example, i) => (
        <Card key={example.label} explain={example.explain} column={i}>
          <DebugCanvas
            label={example.label}
            settings={example.settings}
            imageSrc={example.image}
            animate={example.settings.gridSize > 1}
            onClick={() => onExampleClick(example)}
          />
        </Card>
      ))}

      {/* drawn in 3D from a baked file, in the middle of its own row */}
      <Card explain="impostor" wide>
        <Suspense fallback={<div className="w-full aspect-square" />}>
          <ImpostorCanvas
            label="Octahedral impostor"
            onClick={onImpostorClick}
          />
        </Suspense>
      </Card>
    </div>
  );
}
