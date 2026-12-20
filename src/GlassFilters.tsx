import { useEffect, useState } from "react";

// Static rounded-rectangle maps: a neutral center and a refracting curved rim.
function rimMap(width: number, height: number, radius: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  const pixels = ctx.createImageData(width, height);
  const distance = (x: number, y: number) => {
    const dx = Math.abs(x - width / 2) - (width / 2 - radius);
    const dy = Math.abs(y - height / 2) - (height / 2 - radius);
    return (
      Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) +
      Math.min(Math.max(dx, dy), 0) -
      radius
    );
  };
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const d = distance(x, y),
        t = Math.max(0, Math.min(1, -d / 9));
      const strength = d <= 0 ? Math.sin(t * Math.PI) : 0;
      const nx = distance(x + 0.5, y) - distance(x - 0.5, y);
      const ny = distance(x, y + 0.5) - distance(x, y - 0.5);
      const i = (y * width + x) * 4;
      pixels.data[i] = 128 + nx * strength * 110;
      pixels.data[i + 1] = 128 + ny * strength * 110;
      pixels.data[i + 2] = 128;
      pixels.data[i + 3] = 255;
    }
  ctx.putImageData(pixels, 0, 0);
  return canvas.toDataURL();
}

export function GlassFilters() {
  const [maps, setMaps] = useState<string[]>([]);
  useEffect(() => {
    setMaps([rimMap(256, 56, 24), rimMap(160, 96, 18)]);
  }, []);
  return (
    <svg className="glass-definitions" aria-hidden="true">
      <defs>
        {maps.map((map, index) => (
          <filter
            key={index}
            id={`liquid-${index}`}
            x="0"
            y="0"
            width="100%"
            height="100%"
            colorInterpolationFilters="sRGB"
          >
            <feImage
              href={map}
              x="0"
              y="0"
              width="100%"
              height="100%"
              preserveAspectRatio="none"
              result="rim"
            />
            <feDisplacementMap
              in="SourceGraphic"
              in2="rim"
              scale={index ? 14 : 20}
              xChannelSelector="R"
              yChannelSelector="G"
            />
          </filter>
        ))}
      </defs>
    </svg>
  );
}
