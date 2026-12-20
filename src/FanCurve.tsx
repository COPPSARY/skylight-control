import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { Segmented } from "./Segmented";

export type Fan = { factory: number[]; min: number[]; custom: number[] | null };
export type Curves = { mode: number; grid: number[]; cpu: Fan; gpu: Fan };
type Confirm = { title: string; body: string; action: string; run: () => Promise<void> };

const MODE = ["Balanced", "Turbo", "Silent"];
const COLOR = { cpu: "#ff9f0a", gpu: "#0a84ff" };
const W = 300, H = 140, PAD = { l: 26, r: 8, t: 8, b: 18 };
const x = (t: number) => PAD.l + ((t - 30) / 70) * (W - PAD.l - PAD.r);
const y = (p: number) => PAD.t + (1 - p / 100) * (H - PAD.t - PAD.b);
const path = (grid: number[], v: number[]) => v.map((p, i) => `${i ? "L" : "M"}${x(grid[i])},${y(p)}`).join("");

/** Raise or lower one point; neighbours move with it so the curve never slows down as it heats up. */
function move(v: number[], min: number[], i: number, p: number) {
  const n = [...v];
  n[i] = Math.max(min[i], Math.min(100, Math.round(p)));
  for (let j = i + 1; j < n.length; j++) n[j] = Math.max(n[j], n[i]);
  for (let j = i - 1; j >= 0; j--) n[j] = Math.max(min[j], Math.min(n[j], n[i]));
  return n;
}

/** Fan curve editor for the active mode. Lives in the details pane; the panel only shows a tag. */
export function FanCurve({ mode, temp, onConfirm, say, onHint, refresh }: { mode: number; temp: number | null; onConfirm: (c: Confirm) => void; say: (t: string, e?: boolean) => void; onHint: (t: string) => void; refresh: () => void }) {
  const [c, setC] = useState<Curves | null>(null);
  const [error, setError] = useState("");
  const [edit, setEdit] = useState<{ cpu: number[]; gpu: number[] } | null>(null);
  const [which, setWhich] = useState<"both" | "cpu" | "gpu">("both");
  const drag = useRef<number | null>(null);
  const svg = useRef<SVGSVGElement>(null);

  const load = () =>
    call<Curves>("fan_curves", { mode })
      .then((r) => {
        setC(r);
        setEdit({ cpu: r.cpu.custom ?? r.cpu.factory, gpu: r.gpu.custom ?? r.gpu.factory });
        setError("");
      })
      .catch((e) => setError(String(e)));
  useEffect(() => void load(), [mode]);

  if (error) return <p className="muted note">{error}</p>;
  if (!c || !edit) return <p className="muted note">Reading fan curves…</p>;

  const saved = { cpu: c.cpu.custom ?? c.cpu.factory, gpu: c.gpu.custom ?? c.gpu.factory };
  const dirty = edit.cpu.join() !== saved.cpu.join() || edit.gpu.join() !== saved.gpu.join();
  const custom = !!c.cpu.custom;
  const editable = which === "both" ? (["cpu", "gpu"] as const) : ([which] as const);

  const set = (i: number, p: number) =>
    setEdit((e) => e && Object.fromEntries((["cpu", "gpu"] as const).map((f) => [f, editable.includes(f as never) ? move(e[f], c[f].min, i, p) : e[f]])) as typeof e);

  const pointer = (ev: React.PointerEvent) => {
    if (drag.current == null || !svg.current) return;
    const r = svg.current.getBoundingClientRect();
    const py = ((ev.clientY - r.top) / r.height) * H;
    set(drag.current, (1 - (py - PAD.t) / (H - PAD.t - PAD.b)) * 100);
  };
  const lead = editable[0];

  return (
    <div className="fans">
      <Segmented
        label="Edit fan"
        options={[
          { value: "both", label: "Both fans", hint: "Drag a point to move both fans together." },
          { value: "cpu", label: "CPU", hint: "Edit only the CPU fan." },
          { value: "gpu", label: "GPU", hint: "Edit only the GPU fan." },
        ]}
        value={which}
        onChange={setWhich}
        onHint={onHint}
      />
      <svg ref={svg} className="chart" viewBox={`0 0 ${W} ${H}`} onPointerMove={pointer} onPointerUp={() => (drag.current = null)} onPointerLeave={() => (drag.current = null)} role="group" aria-label={`Fan curve for ${MODE[mode]}`}>
        {[25, 50, 75, 100].map((p) => (
          <g key={p}>
            <line x1={PAD.l} x2={W - PAD.r} y1={y(p)} y2={y(p)} className="gridline" />
            <text x={PAD.l - 5} y={y(p) + 3} className="axis" textAnchor="end">{p}%</text>
          </g>
        ))}
        {c.grid.filter((_, i) => i % 2 === 0 || i === 7).map((t) => (
          <text key={t} x={x(t)} y={H - 4} className="axis" textAnchor="middle">{t}°</text>
        ))}
        {/* Below the factory Silent curve is off limits. */}
        <path d={`${path(c.grid, c[lead].min)}L${x(100)},${y(0)}L${x(30)},${y(0)}Z`} className="forbidden" />
        <path d={path(c.grid, c[lead].factory)} className="factory" />
        {temp != null && temp >= 30 && (
          <g>
            <line x1={x(Math.min(temp, 100))} x2={x(Math.min(temp, 100))} y1={PAD.t} y2={y(0)} className="now" />
            <text x={x(Math.min(temp, 100)) + 3} y={PAD.t + 8} className="axis now-label">{temp}°</text>
          </g>
        )}
        {(["gpu", "cpu"] as const).map((f) => (
          <g key={f} opacity={editable.includes(f as never) ? 1 : 0.35}>
            <path d={path(c.grid, edit[f])} fill="none" stroke={COLOR[f]} strokeWidth={2} strokeLinejoin="round" />
            {editable.includes(f as never) && f === lead &&
              edit[f].map((p, i) => (
                <circle
                  key={i}
                  cx={x(c.grid[i])}
                  cy={y(p)}
                  r={5}
                  className="handle"
                  fill={COLOR[f]}
                  tabIndex={0}
                  role="slider"
                  aria-label={`${c.grid[i]} °C`}
                  aria-valuenow={p}
                  aria-valuemin={c[f].min[i]}
                  aria-valuemax={100}
                  onPointerDown={(e) => {
                    (e.target as Element).setPointerCapture?.(e.pointerId);
                    drag.current = i;
                  }}
                  onPointerEnter={() => onHint(`${c.grid[i]} °C → ${p}% fan`)}
                  onKeyDown={(e) => {
                    const d = { ArrowUp: 1, ArrowDown: -1, PageUp: 5, PageDown: -5 }[e.key];
                    if (d) (e.preventDefault(), set(i, p + d));
                  }}
                />
              ))}
          </g>
        ))}
      </svg>
      <div className="legend">
        <span><i style={{ background: COLOR.cpu }} />CPU</span>
        <span><i style={{ background: COLOR.gpu }} />GPU</span>
        <span><i className="dash" />Factory</span>
        <span><i className="zone" />Not allowed</span>
      </div>
      <div className="fan-actions">
        <span className="muted">{dirty ? "Not applied yet" : custom ? "Custom curve" : "Factory curve"}</span>
        {(custom || dirty) && (
          <button
            className="btn small"
            onClick={() =>
              dirty && !custom
                ? load()
                : call("reset_fan_curve", { mode }).then(() => (say(`${MODE[mode]} fans back to factory.`), load(), refresh()), (e) => say(String(e), true))
            }
          >
            {dirty && !custom ? "Discard" : "Reset"}
          </button>
        )}
        <button
          className="btn small primary"
          disabled={!dirty}
          onClick={() =>
            onConfirm({
              title: `Use this fan curve in ${MODE[mode]}?`,
              body: "Fans follow it in this mode until you reset it. Quieter curves let the laptop run hotter; the processor slows itself down before it overheats.",
              action: "Apply",
              run: async () => {
                try {
                  await call("set_fan_curve", { mode, cpu: edit.cpu, gpu: edit.gpu, confirmed: true });
                  say(`Custom fans on for ${MODE[mode]}.`);
                  await load();
                  refresh();
                } catch (e) {
                  say(String(e), true);
                }
              },
            })
          }
        >
          Apply
        </button>
      </div>
    </div>
  );
}
