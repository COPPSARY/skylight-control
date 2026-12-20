import type { Metadata, Viewport } from "next";

import "./globals.css";
import { FloatingNavbar } from "@/components/ui/floating-navbar";
import { Footer } from "@/components/footer";

export const metadata: Metadata = {
  metadataBase: new URL("https://armourless.vercel.app"),
  title: { default: "Armourless — ASUS laptop controls for Windows 11", template: "%s · Armourless" },
  description: "An open-source control panel for ASUS laptops: fan modes, GPU, refresh rate, battery care, keyboard lighting and keyboard shortcuts.",
  icons: { icon: "/logo.svg" },
  openGraph: { title: "Armourless", description: "An open-source control panel for ASUS laptops.", images: ["/shots/panel.png"] },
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
