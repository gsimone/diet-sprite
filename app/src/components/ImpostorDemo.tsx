import { Suspense, lazy, useState } from "react";

import {
  DEFAULT_IMPOSTOR,
  ImpostorBits,
  ImpostorSettings,
  ImpostorShape,
} from "../impostorSettings";
import { Choice, EditorLayout, Row } from "./UploadedImageDebugCanvas";

// three.js comes with it: loaded when it is first shown
const ImpostorCanvas = lazy(() => import("./ImpostorCanvas"));

const SHAPES: { value: ImpostorShape; label: string }[] = [
  { value: "rectangles", label: "Quads" },
  { value: "trapezoids", label: "Trapezoids" },
];

/** The size of a side of a strip in the file. Kept as text: the choices are compared as they are. */
const BITS: { value: `${ImpostorBits}`; label: string }[] = [
  { value: "4", label: "4 bits" },
  { value: "8", label: "8 bits" },
  { value: "16", label: "16 bits" },
];

const VIEWS = [
  { value: true, label: "3 blended" },
  { value: false, label: "Nearest" },
] as const;

/**
 * The octahedral impostor, with what it can be drawn with: the shape of its quads, the size of
 * their numbers in the file, and whether the three views around the camera are blended.
 */
export function ImpostorDemo() {
  const [settings, setSettings] = useState<ImpostorSettings>(DEFAULT_IMPOSTOR);

  const update = (change: Partial<ImpostorSettings>) =>
    setSettings((current) => ({ ...current, ...change }));

  return (
    <EditorLayout
      resting="impostor"
      controls={
        <>
          <Row label="Geometry" explain={`impostor.shape.${settings.shape}`}>
            <Choice
              value={settings.shape}
              options={SHAPES}
              explain="impostor.shape"
              onChange={(shape) => update({ shape })}
            />
          </Row>
          <Row label="Stored in" explain={`impostor.bits.${settings.bits}`}>
            <Choice
              value={`${settings.bits}` as `${ImpostorBits}`}
              options={BITS}
              explain="impostor.bits"
              onChange={(bits) =>
                update({ bits: Number(bits) as ImpostorBits })
              }
            />
          </Row>
          <Row label="Views" explain={`impostor.blend.${settings.blend}`}>
            <Choice
              value={settings.blend}
              options={VIEWS}
              explain="impostor.blend"
              onChange={(blend) => update({ blend })}
            />
          </Row>

          <div className="col-span-2 h-2" />

          <p className="col-span-2 text-right text-xs leading-relaxed opacity-40">
            Drag to look around.
          </p>
        </>
      }
    >
      <Suspense fallback={null}>
        <ImpostorCanvas settings={settings} interactive />
      </Suspense>
    </EditorLayout>
  );
}
