import { Explainer as ExplainerContent } from "../explainers";

/** What a variant is, when to use it and what it costs. */
export function Explainer({
  explainer,
  showTitle = true,
}: {
  explainer: ExplainerContent;
  showTitle?: boolean;
}) {
  return (
    <div className="text-xs leading-relaxed text-white text-left">
      {showTitle && (
        <div className="text-[11px] uppercase tracking-[0.14em] font-bold text-[rgb(255,26,125)] mb-2">
          {explainer.title}
        </div>
      )}
      <p className="opacity-80">{explainer.what}</p>
      {explainer.when && <Part label="When to use it" text={explainer.when} />}
      {explainer.cost && <Part label="What it costs" text={explainer.cost} />}
    </div>
  );
}

function Part({ label, text }: { label: string; text: string }) {
  return (
    <>
      <div className="mt-3 text-[10px] uppercase tracking-[0.14em] opacity-40">
        {label}
      </div>
      <p className="opacity-80">{text}</p>
    </>
  );
}
