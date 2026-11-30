import { useEffect, useRef, useState } from "react";
import { PolygonGenerator } from "diet-sprite";
import NumberFlow from "@number-flow/react";
import { cx } from "class-variance-authority";

import defaultImage from "../../assets/cloud.png";
import { DEFAULT_FPS } from "../constants";
import { DEFAULT_SETTINGS, DemoSettings, createBaker } from "../settings";

/** The most frames that are baked to tell the area and the time of a flipbook. */
const MAX_MEASURED_FRAMES = 256;

interface DebugCanvasProps {
  /** What to generate. Keep the same object between renders, a new one generates again. */
  settings?: DemoSettings;
  imageSrc?: string;
  animate?: boolean;
  size?: number;
  fps?: number;
  /** Called with the geometry of the first frame, and the settings it was made with */
  onPolygonGenerated?: (
    polygon: PolygonGenerator,
    settings: DemoSettings
  ) => void;
  showBackgroundNumber?: boolean;
  /** A name for what the canvas shows, over its numbers */
  label?: string;
  onClick?: () => void;
}

/** The frames to measure: all of them, or as many as allowed, evenly spread. */
function framesToMeasure(count: number) {
  const length = Math.min(count, MAX_MEASURED_FRAMES);
  return Array.from({ length }, (_, i) => Math.floor((i * count) / length));
}

export function DebugCanvas({
  settings = DEFAULT_SETTINGS,
  imageSrc = defaultImage,
  animate = false,
  size = 256,
  fps = DEFAULT_FPS,
  onPolygonGenerated,
  showBackgroundNumber = false,
  label,
  onClick,
}: DebugCanvasProps) {
  const [debugCanvas, setDebugCanvas] = useState<HTMLCanvasElement | null>(
    null
  );
  const [areaReduction, setAreaReduction] = useState(0);
  const [containerSize, setContainerSize] = useState(size);
  const containerRef = useRef<HTMLDivElement>(null);
  const generationTimeRef = useRef<HTMLDivElement>(null);
  const animationFrameRef = useRef<number | null>(null);
  const imageRef = useRef<HTMLImageElement | null>(null);
  const onPolygonGeneratedRef = useRef(onPolygonGenerated);
  onPolygonGeneratedRef.current = onPolygonGenerated;

  // Measure container size
  useEffect(() => {
    if (!containerRef.current) return;

    const resizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const { width, height } = entry.contentRect;
        const minSize = Math.min(width, height);
        if (minSize > 0) {
          setContainerSize(minSize);
        }
      }
    });

    resizeObserver.observe(containerRef.current);

    return () => {
      resizeObserver.disconnect();
    };
  }, []);

  // Clear canvas immediately when it's set to prevent showing old content
  useEffect(() => {
    if (!debugCanvas) return;

    // Set dimensions to 0 initially to ensure it's cleared
    debugCanvas.width = 0;
    debugCanvas.height = 0;
  }, [debugCanvas]);

  useEffect(() => {
    if (!debugCanvas) return;

    // If image is already loaded and imageSrc hasn't changed, reuse it
    const cachedImage = imageRef.current;
    const shouldReuseImage =
      cachedImage && cachedImage.src === imageSrc && cachedImage.complete;

    const image = shouldReuseImage ? cachedImage : new Image();

    if (!shouldReuseImage) {
      image.src = imageSrc;
    }

    let cancelled = false;

    const generate = async () => {
      // Set canvas dimensions immediately to clear old content
      // Setting width/height automatically clears the canvas
      const baseSize = containerSize / 2;
      const scale = 4;
      const dpr = window.devicePixelRatio || 1;
      const padding = 0.2;
      const contentWidth = baseSize * scale * dpr;
      const contentHeight = baseSize * scale * dpr;
      const paddingX = contentWidth * padding;
      const paddingY = contentHeight * padding;
      const width = contentWidth + paddingX * 2;
      const height = contentHeight + paddingY * 2;
      debugCanvas.width = width;
      debugCanvas.height = height;

      const ctx = debugCanvas.getContext("2d");
      if (!ctx) return;

      // Bake the frames that are measured. A flipbook of up to 256 frames is baked whole here,
      // a longer one bakes the rest of its frames as they come up.
      const t0 = performance.now();

      const baker = createBaker(image, settings);
      const measured = framesToMeasure(baker.count);

      let area = 0;
      let vertices = 0;
      for (const frame of measured) {
        const polygon = baker.bake(frame);
        area += polygon.data.areaReduction;
        vertices += polygon.positions.length / 3;
      }

      const dt = performance.now() - t0;

      area /= measured.length;
      vertices = Math.round(vertices / measured.length);

      onPolygonGeneratedRef.current?.(baker.bake(0), settings);

      setAreaReduction(area * 100);

      const time = `${dt.toFixed(dt < 10 ? 2 : 1)}ms`;
      generationTimeRef.current!.textContent =
        baker.count === 1
          ? `${vertices} vertices · generated in ${time}`
          : measured.length === baker.count
          ? `${baker.count} frames × ${vertices} vertices · generated in ${time}`
          : `${baker.count} frames × ${vertices} vertices · ${measured.length} generated in ${time}`;

      // Calculate actual sprite dimensions to get correct aspect ratio
      const [cols, rows] = baker.slices;
      const spriteWidth = image.width / cols;
      const spriteHeight = image.height / rows;
      const spriteAspect = spriteWidth / spriteHeight;

      // Adjust content dimensions to maintain correct aspect ratio of the sprite
      let actualContentWidth = contentWidth;
      let actualContentHeight = contentHeight;
      let offsetX = paddingX;
      let offsetY = paddingY;

      if (spriteAspect > 1) {
        // Wider than tall
        actualContentHeight = contentWidth / spriteAspect;
        offsetY = paddingY + (contentHeight - actualContentHeight) / 2;
      } else {
        // Taller than wide
        actualContentWidth = contentHeight * spriteAspect;
        offsetX = paddingX + (contentWidth - actualContentWidth) / 2;
      }

      // Positions are normalized [-0.5, 0.5], need to transform to canvas space with offset
      const toCanvasX = (x: number) => (x + 0.5) * actualContentWidth + offsetX;
      const toCanvasY = (y: number) =>
        (0.5 - y) * actualContentHeight + offsetY; // flip Y

      // What the geometry draws, tinted. It goes under the image, so that the tint is left
      // where the geometry is drawn and the image has nothing
      const fillPolygon = (polygon: PolygonGenerator) => {
        const p = polygon.positions;

        ctx.fillStyle = "rgba(255, 26, 125, 0.2)";
        ctx.beginPath();

        for (let i = 0; i < polygon.index.length; i += 3) {
          const [a, b, c] = [0, 1, 2].map((k) => polygon.index[i + k] * 3);

          ctx.moveTo(toCanvasX(p[a]), toCanvasY(p[a + 1]));
          ctx.lineTo(toCanvasX(p[b]), toCanvasY(p[b + 1]));
          ctx.lineTo(toCanvasX(p[c]), toCanvasY(p[c + 1]));
          ctx.closePath();
        }

        // one fill for all the triangles: where two of them touch, the tint is not doubled
        ctx.fill();
      };

      const drawPolygon = (polygon: PolygonGenerator) => {
        // Draw white rectangle representing the original sprite quad
        ctx.strokeStyle = "rgba(255, 255, 255, 0.12)";
        ctx.lineWidth = 1 * scale * dpr;
        ctx.setLineDash([3 * scale * dpr, 3 * scale * dpr]);
        ctx.strokeRect(
          toCanvasX(-0.5),
          toCanvasY(0.5),
          actualContentWidth,
          actualContentHeight
        );

        // Count the triangles on each edge, to tell the inner edges from the outline
        const edgeMap = new Map<string, number>();
        const edgeKey = (a: number, b: number) =>
          a < b ? `${a},${b}` : `${b},${a}`;

        const p = polygon.positions;

        for (let i = 0; i < polygon.index.length; i += 3) {
          // A quad of a frame that has nothing on its rows has no width: it is not drawn
          const [a, b, c] = [0, 1, 2].map((k) => polygon.index[i + k] * 3);
          const doubleArea =
            (p[b] - p[a]) * (p[c + 1] - p[a + 1]) -
            (p[c] - p[a]) * (p[b + 1] - p[a + 1]);
          if (Math.abs(doubleArea) < 1e-9) continue;

          for (let k = 0; k < 3; k++) {
            const key = edgeKey(
              polygon.index[i + k],
              polygon.index[i + ((k + 1) % 3)]
            );
            edgeMap.set(key, (edgeMap.get(key) || 0) + 1);
          }
        }

        // Draw edges with dashed style for inner edges
        ctx.strokeStyle = "rgb(255, 26, 125)";
        ctx.lineWidth = 1 * scale * dpr;

        for (const [key, count] of edgeMap) {
          const [a, b] = key.split(",").map(Number);

          ctx.setLineDash(count > 1 ? [3 * scale * dpr, 3 * scale * dpr] : []);

          ctx.beginPath();
          ctx.moveTo(
            toCanvasX(polygon.positions[a * 3]),
            toCanvasY(polygon.positions[a * 3 + 1])
          );
          ctx.lineTo(
            toCanvasX(polygon.positions[b * 3]),
            toCanvasY(polygon.positions[b * 3 + 1])
          );
          ctx.stroke();
        }

        // Reset line dash
        ctx.setLineDash([]);
      };

      if (animate) {
        // Animation mode: cycle through atlas frames, each with its own geometry
        let currentFrame = 0;
        const frameDuration = 1000 / fps;
        let lastFrameTime = 0;

        const animationLoop = (timestamp: number) => {
          if (timestamp - lastFrameTime >= frameDuration) {
            // Clear canvas
            ctx.clearRect(0, 0, width, height);

            // Calculate current frame position in atlas
            const col = currentFrame % cols;
            const row = Math.floor(currentFrame / cols);
            const sx = col * spriteWidth;
            const sy = row * spriteHeight;

            fillPolygon(baker.bake(currentFrame));

            // Draw current sprite frame with correct aspect ratio
            ctx.imageSmoothingEnabled = false;
            ctx.drawImage(
              image,
              sx,
              sy,
              spriteWidth,
              spriteHeight,
              offsetX,
              offsetY,
              actualContentWidth,
              actualContentHeight
            );

            // Draw the geometry of the frame on top
            drawPolygon(baker.bake(currentFrame));

            // Update frame
            currentFrame = (currentFrame + 1) % baker.frames;
            lastFrameTime = timestamp;
          }

          animationFrameRef.current = requestAnimationFrame(animationLoop);
        };

        animationFrameRef.current = requestAnimationFrame(animationLoop);
      } else {
        // Static mode: draw once with correct aspect ratio
        const polygon = baker.bake(0);
        const bitmap = await createImageBitmap(polygon.imageData);
        if (cancelled) return;

        fillPolygon(polygon);

        ctx.imageSmoothingEnabled = false;
        ctx.drawImage(
          bitmap,
          offsetX,
          offsetY,
          actualContentWidth,
          actualContentHeight
        );

        drawPolygon(polygon);
      }
    };

    // Handle image load - if already cached/complete, generate immediately
    if (shouldReuseImage || image.complete) {
      imageRef.current = image;
      generate();
    } else {
      image.onload = () => {
        if (cancelled) return;
        imageRef.current = image;
        generate();
      };
    }

    return () => {
      cancelled = true;
      if (animationFrameRef.current) {
        cancelAnimationFrame(animationFrameRef.current);
        animationFrameRef.current = null;
      }
      // Only clear imageRef if imageSrc is changing (not just other params)
      if (!shouldReuseImage) {
        imageRef.current = null;
      }
    };
  }, [debugCanvas, imageSrc, settings, animate, containerSize, fps]);

  return (
    <div
      ref={containerRef}
      className={`relative w-full aspect-square ${
        onClick ? "cursor-pointer transition-transform" : ""
      }`}
      onClick={(e) => {
        e.stopPropagation();
        onClick?.();
      }}
    >
      <canvas ref={setDebugCanvas} className="w-full h-full" />
      {/* under the frame, which ends at 6/7 of the canvas */}
      <div className="absolute top-[90%] left-0 right-0 pointer-events-none text-white flex flex-col items-center justify-center gap-1">
        {label && (
          <div className="text-[11px] uppercase tracking-[0.14em] text-[rgb(255,26,125)] font-bold">
            {label}
          </div>
        )}
        <div
          className={cx(
            "font-bold transition-all duration-300 ease-in-out",
            areaReduction < 0 ? "text-red-400" : "text-white"
          )}
        >
          {(areaReduction * -1).toFixed(2)}% area
        </div>
        {showBackgroundNumber && (
          <div className="absolute text-[10rem] -mt-2 opacity-[0.03] font-extrabold text-nowrap">
            <NumberFlow
              value={areaReduction * -1}
              format={{ minimumFractionDigits: 2, maximumFractionDigits: 2 }}
            />
            %
          </div>
        )}
        <div
          ref={generationTimeRef}
          className="text-xs opacity-50 whitespace-nowrap"
        >
          0ms
        </div>
      </div>
    </div>
  );
}
