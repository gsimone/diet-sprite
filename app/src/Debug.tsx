import { useState } from "react";
import { PolygonGenerator } from "diet-sprite";
import { useDropzone } from "react-dropzone";
import { cx } from "class-variance-authority";

import logo from "../assets/dietsprite.svg";
import { downloadGLTF } from "./utils";

import { UploadedImageDebugCanvasWithControls } from "./components/UploadedImageDebugCanvas";
import { DebugExamples, Example } from "./components/DebugExamples";
import { ImpostorDemo } from "./components/ImpostorDemo";
import { DebugDropzone } from "./components/DebugDropzone";
import { Footer } from "./components/Footer";
import { CodeBlock } from "./components/CodeBlock";
import { AgentPrompt } from "./components/AgentPrompt";
import { DemoSettings } from "./settings";

function Debug() {
  const [uploadedImage, setUploadedImage] = useState<string | null>(null);
  // the settings an example starts the editor with; an image that was dropped has none
  const [initialSettings, setInitialSettings] = useState<
    DemoSettings | undefined
  >(undefined);
  const [polygon, setPolygon] = useState<PolygonGenerator | null>(null);
  const [settings, setSettings] = useState<DemoSettings | null>(null);
  const [showCode, setShowCode] = useState(false);
  const [showAgentPrompt, setShowAgentPrompt] = useState(false);
  // the impostor has its own page: it is drawn from baked files, not from the settings
  const [showImpostor, setShowImpostor] = useState(false);

  const onDrop = (acceptedFiles: File[]) => {
    const file = acceptedFiles[0];
    if (file) {
      const reader = new FileReader();
      reader.onload = () => {
        setInitialSettings(undefined);
        setUploadedImage(reader.result as string);
        setPolygon(null); // Reset polygon when new image is uploaded
      };
      reader.readAsDataURL(file);
    }
  };

  const handleDownload = () => {
    if (polygon) {
      downloadGLTF(polygon, "sprite.gltf");
    }
  };

  const handleExampleClick = (example: Example) => {
    setInitialSettings(example.settings);
    setUploadedImage(example.image);
  };

  const handlePolygonGenerated = (
    poly: PolygonGenerator | null,
    generatedWith: DemoSettings
  ) => {
    setPolygon(poly);
    setSettings(generatedWith);
  };

  const { getRootProps, getInputProps, isDragActive } = useDropzone({
    onDrop,
    accept: {
      "image/*": [".png", ".jpg", ".jpeg", ".gif", ".webp"],
    },
    multiple: false,
    noKeyboard: true,
    disabled: !!uploadedImage || showImpostor,
  });

  return (
    <div
      className={cx("w-full h-screen m-0 p-0 bg-[#0C1116]", "overflow-hidden")}
      {...(uploadedImage || showImpostor ? {} : getRootProps())}
    >
      <div className="fixed left-[90px] top-[60px] text-[rgb(255,26,125)] font-bold z-50">
        <img src={logo} alt="logo" className="w-full h-full" />
      </div>

      <Footer
        isDragActive={isDragActive}
        isOpen={!!uploadedImage || showImpostor}
        polygon={uploadedImage ? polygon : null}
        onBackToExamples={() => {
          setUploadedImage(null);
          setShowImpostor(false);
        }}
        onDownload={handleDownload}
        onShowCode={() => setShowCode(true)}
        onShowAgentPrompt={() => setShowAgentPrompt(true)}
      />

      <AgentPrompt
        isOpen={showAgentPrompt}
        onClose={() => setShowAgentPrompt(false)}
      />

      {polygon && settings && (
        <CodeBlock
          isOpen={showCode}
          polygon={polygon}
          settings={settings}
          onClose={() => setShowCode(false)}
        />
      )}

      {showImpostor && (
        <div className="h-screen flex items-center justify-center relative">
          <ImpostorDemo />
        </div>
      )}

      {!uploadedImage && !showImpostor && (
        <>
          <div
            className={cx(
              // relative: the hidden input of the dropzone is positioned, and stays in here instead
              // of making the page taller than the window
              "relative transition-all duration-300 ease-in-out h-screen overflow-y-auto dark-scrollbar fade-under-chrome",
              isDragActive && "opacity-20"
            )}
          >
            <div className="min-h-full flex items-center justify-center pt-[130px] pb-[150px]">
              <DebugExamples
                onExampleClick={handleExampleClick}
                onImpostorClick={() => setShowImpostor(true)}
              />
            </div>
            <input {...getInputProps()} />
          </div>

          <DebugDropzone isDragActive={isDragActive} />
        </>
      )}

      {uploadedImage && (
        <div className="relative">
          {/* First section: Debug Canvas */}
          <div className="h-screen flex items-center justify-center relative">
            <UploadedImageDebugCanvasWithControls
              uploadedImage={uploadedImage}
              initialSettings={initialSettings}
              onClearImage={() => setUploadedImage(null)}
              onPolygonGenerated={handlePolygonGenerated}
            />
          </div>
        </div>
      )}
    </div>
  );
}

export default Debug;
