import type { NextConfig } from "next";

// Exportación estática: la web es HTML + JS sin servidor propio. En producción la sirve
// el comm server, y en desarrollo `next dev`.
const config: NextConfig = {
  output: "export",
  trailingSlash: true,
  images: { unoptimized: true },
  devIndicators: false,
};

export default config;
