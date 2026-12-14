import { useEffect, useMemo, useRef, useState, type PointerEvent } from 'react';

export interface LossPoint {
  step: number;
  loss: number;
}

/** The drawing area in CSS pixels, and the margins around the plot (they follow the UI scale). */
interface Frame {
  W: number;
  H: number;
  PAD: { top: number; right: number; bottom: number; left: number };
}

function frameFor(box: HTMLElement | null): Frame {
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  return {
    W: Math.max(240, box?.clientWidth ?? 640),
    H: Math.max(140, box?.clientHeight ?? 220),
    PAD: { top: 0.9 * rem, right: 3.6 * rem, bottom: 1.9 * rem, left: 2.9 * rem },
  };
}

/** Round numbers for the axis: about `count` of them, covering min..max. */
function ticks(min: number, max: number, count: number): number[] {
  const span = max - min || 1;
  const raw = span / count;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * power).find((s) => span / s <= count) ?? power * 10;
  const out: number[] = [];
  for (let v = Math.ceil(min / step) * step; v <= max + step * 1e-6; v += step) out.push(Number(v.toFixed(10)));
  return out;
}

/** A loss as text. A real run ends close to zero, so very small values keep a fourth decimal. */
export function lossText(loss: number): string {
  if (loss >= 10) return loss.toFixed(1);
  return loss > 0 && loss < 0.001 ? loss.toFixed(4) : loss.toFixed(3);
}

const fmt = lossText;

/**
 * Training loss by step: one thin line on a quiet grid, the first and latest values named, and a
 * crosshair that reads out the step under the pointer. The same numbers are in a table for
 * anyone who cannot use the picture.
 */
export function LossChart({ points, totalSteps }: { points: LossPoint[]; totalSteps: number | null }) {
  const [hover, setHover] = useState<number | null>(null);
  const [table, setTable] = useState(false);
  const svg = useRef<SVGSVGElement>(null);
  // The chart is drawn at the size of its box, one unit per pixel, so it fills the width and its
  // text stays the size of the text around it.
  const box = useRef<HTMLDivElement>(null);
  const [frame, setFrame] = useState<Frame>(() => frameFor(null));
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => setFrame(frameFor(el));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [points.length === 0]);
  const { W, H, PAD } = frame;

  const scale = useMemo(() => {
    const lastStep = Math.max(totalSteps ?? 0, ...points.map((p) => p.step), 1);
    const losses = points.map((p) => p.loss);
    const top = Math.max(...losses, 0.001);
    const bottom = Math.min(...losses, top);
    // A little air above and below, and never a flat zero-height range.
    const pad = (top - bottom) * 0.08 || top * 0.1;
    const yMin = Math.max(0, bottom - pad);
    const yMax = top + pad;
    const x = (step: number) => PAD.left + (step / lastStep) * (W - PAD.left - PAD.right);
    const y = (loss: number) => PAD.top + (1 - (loss - yMin) / (yMax - yMin)) * (H - PAD.top - PAD.bottom);
    return { lastStep, yMin, yMax, x, y };
  }, [points, totalSteps, W, H, PAD]);

  if (points.length === 0) {
    return (
      <div className="loss-empty" data-testid="loss-chart-empty">
        The loss appears here once training starts. It should fall as the model learns your examples.
      </div>
    );
  }

  const first = points[0]!;
  const last = points[points.length - 1]!;
  const line = points.map((p) => `${scale.x(p.step).toFixed(1)},${scale.y(p.loss).toFixed(1)}`).join(' ');
  const yTicks = ticks(scale.yMin, scale.yMax, 4);
  const xTicks = ticks(0, scale.lastStep, 5).filter((t) => Number.isInteger(t));
  const active = hover != null ? points[hover] : undefined;

  const onMove = (event: PointerEvent<SVGSVGElement>) => {
    const rect = svg.current?.getBoundingClientRect();
    if (!rect) return;
    const px = ((event.clientX - rect.left) / rect.width) * W;
    // The crosshair snaps to the nearest measured step.
    let best = 0;
    let distance = Infinity;
    points.forEach((p, i) => {
      const d = Math.abs(scale.x(p.step) - px);
      if (d < distance) {
        distance = d;
        best = i;
      }
    });
    setHover(best);
  };

  return (
    <figure className="loss" data-testid="loss-chart" data-points={points.length}>
      <div className="loss-readout num" aria-live="off">
        {active ? (
          <>
            <b data-testid="loss-hover">{fmt(active.loss)}</b> at step {active.step}
          </>
        ) : (
          <>
            <b data-testid="loss-latest">{fmt(last.loss)}</b> at step {last.step}
            {points.length > 1 && (
              <span className="muted">
                {' '}
                · started at {fmt(first.loss)}
              </span>
            )}
          </>
        )}
      </div>
      <div className="loss-plot" ref={box}>
      <svg
        ref={svg}
        viewBox={`0 0 ${W} ${H}`}
        width={W}
        height={H}
        role="img"
        aria-label={`Training loss by step: ${fmt(first.loss)} at step ${first.step}, ${fmt(last.loss)} at step ${last.step}.`}
        onPointerMove={onMove}
        onPointerDown={onMove}
        onPointerLeave={() => setHover(null)}
      >
        {yTicks.map((t) => (
          <g key={`y${t}`}>
            <line className="loss-grid" x1={PAD.left} x2={W - PAD.right} y1={scale.y(t)} y2={scale.y(t)} />
            <text className="loss-tick" x={PAD.left - 8} y={scale.y(t)} textAnchor="end" dominantBaseline="middle">
              {t >= 10 ? t.toFixed(0) : t.toFixed(2).replace(/0$/, '')}
            </text>
          </g>
        ))}
        {xTicks.map((t) => (
          <text key={`x${t}`} className="loss-tick" x={scale.x(t)} y={H - PAD.bottom + PAD.bottom * 0.55} textAnchor="middle">
            {t}
          </text>
        ))}
        <line className="loss-axis" x1={PAD.left} x2={W - PAD.right} y1={H - PAD.bottom} y2={H - PAD.bottom} />
        <text className="loss-tick" x={W - PAD.right + 8} y={H - PAD.bottom} dominantBaseline="middle">
          step
        </text>
        <polyline className="loss-line" points={line} />
        {/* The latest value is named at the end of the line; the first one is in the readout. */}
        <circle className="loss-dot" cx={scale.x(last.step)} cy={scale.y(last.loss)} r="4" />
        {!active && (
          <text className="loss-label" x={scale.x(last.step) + 9} y={scale.y(last.loss)} dominantBaseline="middle">
            {fmt(last.loss)}
          </text>
        )}
        {active && (
          <g>
            <line className="loss-cross" x1={scale.x(active.step)} x2={scale.x(active.step)} y1={PAD.top} y2={H - PAD.bottom} />
            <circle className="loss-dot loss-dot-hover" cx={scale.x(active.step)} cy={scale.y(active.loss)} r="5" />
          </g>
        )}
      </svg>
      </div>
      <figcaption className="loss-caption">
        <span>Loss: how far the model's answers are from your examples. Lower is better; it should fall and level off.</span>
        <button type="button" className="btn btn-sm btn-quiet" aria-expanded={table} onClick={() => setTable((v) => !v)} data-testid="loss-table-toggle">
          {table ? 'Hide the numbers' : 'Show the numbers'}
        </button>
      </figcaption>
      {table && (
        <div className="table-scroll loss-table" data-testid="loss-table">
          <table className="table">
            <thead>
              <tr>
                <th>Step</th>
                <th>Loss</th>
              </tr>
            </thead>
            <tbody>
              {points.map((p) => (
                <tr key={p.step}>
                  <td className="num">{p.step}</td>
                  <td className="num">{fmt(p.loss)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </figure>
  );
}
