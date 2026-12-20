"use client";

import { animate, stagger } from "animejs";
import { useEffect, useRef } from "react";

// Sample the two paths in the app icon at regular intervals.
const outlines = [
  [[50,9],[86,24],[81,61],[50,91],[19,61],[14,24],[50,9]],
  [[30,68],[50,27],[70,68],[60,68],[50,45],[40,68],[30,68]],
];

export function Airflow() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current!;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const context = ctx;
    const reduced = matchMedia("(prefers-reduced-motion: reduce)");
    const hero = canvas.parentElement!;
    const dots = outlines.flatMap((points, shape) => points.slice(1).flatMap(([x,y], i) => {
      const [a,b] = points[i];
      const count = Math.ceil(Math.hypot(x-a,y-b)*1.6);
      return Array.from({ length: count }, (_, j) => ({
        x: (a+(x-a)*j/count-50)*4.3, y: (b+(y-b)*j/count-50)*4.3, shape,
      }));
    }));
    const intro = { value: reduced.matches ? 1 : 0 };
    const build = reduced.matches ? null : animate(intro, { value:1, duration:1550, ease:"outExpo" });
    const reveal = reduced.matches ? null : animate(hero.querySelectorAll(".intro > *"), {
      translateY:[18,0], opacity:[0,1], duration:680, delay:stagger(85), ease:"outQuart",
    });
    let frame = 0, visible = false, last = 0;
    let mx = 0, my = 0, tx = 0, ty = 0, power = 0, target = 0;
    function move(e: PointerEvent) {
      const box = canvas.getBoundingClientRect();
      tx = (e.clientX-box.left)/box.width*640-320;
      ty = (e.clientY-box.top)/box.height*480-240;
      target = 1;
    }
    function reset() { target = 0; }
    function draw(now: number) {
      const still = reduced.matches;
      if (visible && !still) frame = requestAnimationFrame(draw);
      if (!still && now-last < 30) return;
      last = now;
      const t = still ? 0 : now/1000;
      if (still) power = 0;
      mx += (tx-mx)*.16;
      my += (ty-my)*.16;
      power += ((still ? 0 : target)-power)*.13;
      context.clearRect(-320,-240,640,480);
      // Air currents passing behind the shield.
      for (let row=0; row<32; row++) {
        context.fillStyle = row<16 ? "#518aff" : "#55edff";
        context.globalAlpha = .12+.36*Math.sin(Math.PI*row/32);
        context.beginPath();
        for (let x=-320+(t*24)%6; x<320; x+=6) {
          const y = 85*Math.sin(x*.011+t*.55+row*.052)+4*(row-16)+34*Math.sin(x*.021-t*.8);
          const size = .9+.65*Math.cos(x*.025+t+row*.1);
          context.rect(x,y,size,size);
        }
        context.fill();
      }
      context.globalCompositeOperation = "lighter";
      const angle = .24*Math.sin(t*.85)+mx*power*.0015;
      const sin = Math.sin(angle), cos = Math.cos(angle);
      for (let layer=15; layer>=0; layer--) {
        const depth = layer/15;
        context.globalAlpha = layer ? .45-depth*.30 : 1;
        context.fillStyle = layer===0 ? "#c5fbff" : layer<6 ? "#28b6ff" : "#5854ff";
        context.beginPath();
        for (const dot of dots) {
          const scatter = still ? 0 : (1-intro.value)*(1+depth);
          const z = depth*(42+8*Math.sin(t*1.6+dot.y*.021));
          let x = dot.x*cos+z*(sin-.45)+scatter*250*Math.sin(dot.y*.07+depth);
          let y = dot.y+z*.53+6*Math.sin(t*1.4)+my*power*.04+scatter*dot.x;
          const dx=x-mx, dy=y-my;
          const push = power*Math.max(0,1-(dx*dx+dy*dy)/6500)**3;
          x += dx*push;
          y += dy*push;
          const r = dot.shape ? 1.65 : 1.35;
          context.rect(x-r,y-r,2*r,2*r);
        }
        context.fill();
      }
      context.globalCompositeOperation = "source-over";
      context.globalAlpha = 1;
    }
    ctx.setTransform(2,0,0,2,640,480);
    function refresh() {
      cancelAnimationFrame(frame);
      if (visible) draw(performance.now());
    }
    const observer = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
      refresh();
    });
    observer.observe(canvas);
    reduced.addEventListener("change", refresh);
    canvas.addEventListener("pointermove", move);
    canvas.addEventListener("pointerleave", reset);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      build?.revert();
      reveal?.revert();
      reduced.removeEventListener("change", refresh);
      canvas.removeEventListener("pointermove", move);
      canvas.removeEventListener("pointerleave", reset);
    };
  }, []);
  return <canvas ref={ref} className="airflow" width="1280" height="960" aria-hidden="true" />;
}
