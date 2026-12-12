import type { Metadata } from "next";

import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "./globals.css";

export const metadata: Metadata = {
  title: "Trama · pagos sobre TiKV",
  description: "Sitio de práctica: transferencias firmadas en el navegador, aprobadas desde el celular y ordenadas en un TANGLE sobre TiKV.",
  icons: {
    icon: "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Cpath d='M4 24 16 8 28 24' fill='none' stroke='%233346D3' stroke-width='3'/%3E%3Ccircle cx='16' cy='8' r='4' fill='%2317202B'/%3E%3Ccircle cx='4' cy='24' r='3.5' fill='%233346D3'/%3E%3Ccircle cx='28' cy='24' r='3.5' fill='%233346D3'/%3E%3C/svg%3E",
  },
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="es">
      <body>{children}</body>
    </html>
  );
}
