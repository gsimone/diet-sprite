import { PointerEvent, useEffect, useRef, useState } from "react";
import {
  BufferAttribute,
  BufferGeometry,
  Group,
  InstancedBufferGeometry,
  Line,
  LineDashedMaterial,
  LineSegments,
  LinearFilter,
  NearestFilter,
  PerspectiveCamera,
  Scene,
  ShaderMaterial,
  TextureLoader,
  WebGLRenderer,
} from "three";

import impostorImage from "../../assets/impostor.png";
import rectangles4 from "../../assets/strips/impostor-rectangles-4.strips?url";
import rectangles8 from "../../assets/strips/impostor-rectangles-8.strips?url";
import rectangles16 from "../../assets/strips/impostor-rectangles-16.strips?url";
import trapezoids4 from "../../assets/strips/impostor-trapezoids-4.strips?url";
import trapezoids8 from "../../assets/strips/impostor-trapezoids-8.strips?url";
import trapezoids16 from "../../assets/strips/impostor-trapezoids-16.strips?url";

import {
  DEFAULT_IMPOSTOR,
  ImpostorBits,
  ImpostorSettings,
  ImpostorShape,
} from "../impostorSettings";
import {
  DecodedStrips,
  coveredArea,
  decodeStrips,
  meshFromStrips,
  viewsOfImpostor,
} from "../strips";

/**
 * The files, baked from assets/impostor.png with
 * `diet-sprite bake impostor.png --slices 16x16 --format strips --split shared --bits <bits>`,
 * and `--quad-shape trapezoid` for the trapezoids.
 */
const FILES: Record<ImpostorShape, Record<ImpostorBits, string>> = {
  rectangles: { 4: rectangles4, 8: rectangles8, 16: rectangles16 },
  trapezoids: { 4: trapezoids4, 8: trapezoids8, 16: trapezoids16 },
};

const PINK = "rgb(255, 26, 125)";

/** The camera is this far, so that the quad takes 5/7 of the canvas as the sprites of the other canvases do. */
const FOV = 30;
const DISTANCE = 0.7 / Math.tan(((FOV / 2) * Math.PI) / 180);

/** How far up and down the camera goes: past this the views are turned from each other. */
const MAX_ELEVATION = 1.0;

const tables = new Map<string, Promise<DecodedStrips>>();

function loadTable(url: string) {
  let table = tables.get(url);

  if (!table) {
    table = fetch(url)
      .then((response) => response.arrayBuffer())
      .then(decodeStrips);
    tables.set(url, table);
  }

  return table;
}

/**
 * The fragment shader of `meshFromStrips`, with what is drawn without being seen tinted: the
 * image is put over a pink that is one fifth there.
 */
const fragmentShader = /* glsl */ `
  uniform sampler2D map;
  uniform ivec3 views;
  uniform vec3 weights;
  uniform ivec2 slices;

  in vec2 vCell;

  vec4 view(int frame) {
    vec2 cell = vec2(frame % slices.x, frame / slices.x);
    vec4 color = texture(map, vec2((cell.x + vCell.x) / float(slices.x), 1.0 - (cell.y + vCell.y) / float(slices.y)));

    return vec4(color.rgb * color.a, color.a);
  }

  void main() {
    vec4 color = view(views.x) * weights.x + view(views.y) * weights.y + view(views.z) * weights.z;
    float under = 0.2 * (1.0 - color.a);

    gl_FragColor = vec4((color.rgb + vec3(1.0, 0.1, 0.49) * under) / (color.a + under), color.a + under);
  }
`;

interface ImpostorCanvasProps {
  settings?: ImpostorSettings;
  /** Lets the camera be dragged around */
  interactive?: boolean;
  label?: string;
  onClick?: () => void;
}

/**
 * An octahedral impostor, drawn from a `.strips` file: the three views around the camera are
 * blended, and the vertex shader merges their strips into the quads that cover them.
 */
export function ImpostorCanvas({
  settings = DEFAULT_IMPOSTOR,
  interactive = false,
  label,
  onClick,
}: ImpostorCanvasProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [canvas, setCanvas] = useState<HTMLCanvasElement | null>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const detailRef = useRef<HTMLDivElement>(null);

  // where the camera is, kept between settings
  const orbit = useRef({
    azimuth: 0.6,
    elevation: 0.3,
    dragged: 0,
    held: false,
  });

  useEffect(() => {
    if (!canvas || !containerRef.current) return;

    const container = containerRef.current;
    const renderer = new WebGLRenderer({
      canvas,
      alpha: true,
      antialias: true,
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));

    const camera = new PerspectiveCamera(FOV, 1, 0.1, 10);
    const scene = new Scene();

    // everything that faces the camera: the quads, their outlines and the outline of the full quad
    const billboard = new Group();
    scene.add(billboard);

    const frame = new Line(
      new BufferGeometry().setAttribute(
        "position",
        new BufferAttribute(
          new Float32Array([
            -0.5, -0.5, 0, 0.5, -0.5, 0, 0.5, 0.5, 0, -0.5, 0.5, 0, -0.5, -0.5,
            0,
          ]),
          3
        )
      ),
      new LineDashedMaterial({
        color: 0xffffff,
        transparent: true,
        opacity: 0.2,
        dashSize: 0.02,
        gapSize: 0.02,
      })
    );
    frame.computeLineDistances();
    billboard.add(frame);

    const resize = () => {
      const size = Math.min(container.clientWidth, container.clientHeight);
      if (size > 0) renderer.setSize(size, size, false);
    };
    const observer = new ResizeObserver(resize);
    observer.observe(container);
    resize();

    let disposed = false;
    let animation = 0;
    let table: DecodedStrips | null = null;
    let uniforms: ShaderMaterial["uniforms"] | null = null;
    const disposables: { dispose: () => void }[] = [
      frame.geometry,
      frame.material,
    ];

    Promise.all([
      new TextureLoader().loadAsync(impostorImage),
      loadTable(FILES[settings.shape][settings.bits]),
    ]).then(([texture, decoded]) => {
      if (disposed) {
        texture.dispose();
        return;
      }

      // the pixels of the image, as the other canvases show them
      texture.magFilter = NearestFilter;
      texture.minFilter = LinearFilter;
      texture.generateMipmaps = false;

      const mesh = meshFromStrips(decoded, texture);
      mesh.material.fragmentShader = fragmentShader;
      mesh.material.depthTest = false;
      billboard.add(mesh);

      // the sides of the same quads, moved by the same vertex shader. A strip that is empty in
      // every view has no width: it is put out of sight, or it would be a line on the border
      const outline = new InstancedBufferGeometry();
      outline.instanceCount = decoded.strips;
      outline.setAttribute("corner", mesh.geometry.getAttribute("corner"));
      outline.setAttribute(
        "stripRows",
        mesh.geometry.getAttribute("stripRows")
      );
      outline.setIndex([0, 1, 1, 3, 3, 2, 2, 0]);
      outline.boundingSphere = mesh.geometry.boundingSphere;

      const lines = new LineSegments(
        outline,
        new ShaderMaterial({
          uniforms: mesh.material.uniforms,
          depthTest: false,
          vertexShader: mesh.material.vertexShader.replace(
            /}\s*$/,
            "if (side.g <= side.r) gl_Position = vec4(0.0, 0.0, 2.0, 1.0); }"
          ),
          fragmentShader: /* glsl */ `
            void main() {
              gl_FragColor = vec4(1.0, 0.1, 0.49, 1.0);
            }
          `,
        })
      );
      lines.renderOrder = 1;
      billboard.add(lines);

      disposables.push(
        texture,
        mesh.geometry,
        mesh.material,
        mesh.material.uniforms.sides.value,
        outline,
        lines.material
      );

      table = decoded;
      uniforms = mesh.material.uniforms;
    });

    let last = performance.now();
    let shownArea = "";

    const render = (now: number) => {
      const seconds = Math.min((now - last) / 1000, 0.1);
      const state = orbit.current;
      last = now;

      // turns on its own, unless it is held or was let go of just now
      if (!state.held && now - state.dragged > 1500) {
        state.azimuth += seconds * 0.4;

        // a canvas that can't be dragged also goes up and down, to show the views from above
        if (!interactive) state.elevation = 0.25 + 0.3 * Math.sin(now / 2600);
      }

      camera.position
        .set(
          Math.cos(state.elevation) * Math.sin(state.azimuth),
          Math.sin(state.elevation),
          Math.cos(state.elevation) * Math.cos(state.azimuth)
        )
        .multiplyScalar(DISTANCE);
      camera.lookAt(0, 0, 0);

      billboard.quaternion.copy(camera.quaternion);

      if (table && uniforms) {
        const { views, weights } = viewsOfImpostor(
          camera.position,
          table.columns
        );

        if (settings.blend) {
          uniforms.views.value = views;
          uniforms.weights.value = weights;
        } else {
          // the view that is the most there, alone
          const nearest = views[weights.indexOf(Math.max(...weights))];

          uniforms.views.value = [nearest, nearest, nearest];
          uniforms.weights.value = [1, 0, 0];
        }

        const area = (
          (coveredArea(table, uniforms.views.value) - 1) *
          100
        ).toFixed(2);

        if (area !== shownArea && areaRef.current && detailRef.current) {
          shownArea = area;
          areaRef.current.textContent = `${area}% area`;
          detailRef.current.textContent = `${
            settings.blend ? "3 views merged" : "1 view"
          } · ${table.strips} quads · ${table.bytes.length.toLocaleString(
            "en-US"
          )} bytes for ${table.frameCount} views`;
        }
      }

      renderer.render(scene, camera);
      animation = requestAnimationFrame(render);
    };

    animation = requestAnimationFrame(render);

    return () => {
      disposed = true;
      cancelAnimationFrame(animation);
      observer.disconnect();
      disposables.forEach((disposable) => disposable.dispose());
      renderer.dispose();
    };
  }, [canvas, settings, interactive]);

  // drag to look around
  const drag = interactive
    ? {
        onPointerDown: (event: PointerEvent) => {
          event.currentTarget.setPointerCapture(event.pointerId);
          orbit.current.held = true;
        },
        onPointerMove: (event: PointerEvent) => {
          const state = orbit.current;
          if (!state.held) return;

          state.azimuth -= event.movementX * 0.008;
          state.elevation = Math.max(
            -MAX_ELEVATION,
            Math.min(MAX_ELEVATION, state.elevation + event.movementY * 0.008)
          );
        },
        onPointerUp: () => {
          orbit.current.held = false;
          orbit.current.dragged = performance.now();
        },
      }
    : {};

  return (
    <div
      ref={containerRef}
      className={`relative w-full aspect-square ${
        onClick ? "cursor-pointer" : interactive ? "cursor-grab" : ""
      }`}
      onClick={(e) => {
        e.stopPropagation();
        onClick?.();
      }}
      {...drag}
    >
      <canvas ref={setCanvas} className="w-full h-full touch-none" />
      {/* under the frame, as the other canvases have it */}
      <div className="absolute top-[90%] left-0 right-0 pointer-events-none text-white flex flex-col items-center justify-center gap-1">
        {label && (
          <div
            className="text-[11px] uppercase tracking-[0.14em] font-bold"
            style={{ color: PINK }}
          >
            {label}
          </div>
        )}
        <div ref={areaRef} className="font-bold">
          &nbsp;
        </div>
        <div ref={detailRef} className="text-xs opacity-50 whitespace-nowrap">
          &nbsp;
        </div>
      </div>
    </div>
  );
}

export default ImpostorCanvas;
