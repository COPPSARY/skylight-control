import type { Metadata, Viewport } from "next";

import "./globals.css";
import { FloatingNavbar } from "@/components/ui/floating-navbar";
import { Footer } from "@/components/footer";

export const metadata: Metadata = {
  metadataBase: new URL("https://armourless.vercel.app"),
  title: { default: "Skylight Control: fans, graphics and battery in one small panel", template: "%s · Skylight Control" },
  description: "A small open-source control panel for your laptop: fan modes, graphics, refresh rate, battery care, keyboard lighting and keyboard shortcuts.",
  icons: { icon: "/logo.svg" },
  openGraph: { title: "Skylight Control", description: "A small open-source control panel for your laptop.", images: ["/shots/panel.png"] },
};
export const viewport: Viewport = { themeColor: "#0c0c0e" };

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body>
        <FloatingNavbar />
        {children}
        <Footer />
      </body>
    </html>
  );
}
