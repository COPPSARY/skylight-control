import type { Metadata, Viewport } from "next";
import { Inter } from "next/font/google";
import "./globals.css";
import { FloatingNavbar } from "@/components/ui/floating-navbar";
import { Footer } from "@/components/footer";

const inter = Inter({ subsets: ["latin"], variable: "--font-inter", display: "swap" });

export const metadata: Metadata = {
  metadataBase: new URL("https://armourless.vercel.app"),
  title: { default: "Armourless — Your laptop. In balance.", template: "%s · Armourless" },
  description: "A 1.4 MB open-source control panel for ASUS laptops: fan modes, GPU, refresh rate, battery care, keyboard lighting and the laptop keys.",
  icons: { icon: "/logo.svg" },
  openGraph: { title: "Armourless", description: "A 1.4 MB open-source control panel for ASUS laptops.", images: ["/shots/panel.png"] },
};
export const viewport: Viewport = { themeColor: "#0c0c0e" };

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" className={inter.variable}>
      <body>
        <FloatingNavbar />
        <div className="pt-20">{children}</div>
        <Footer />
      </body>
    </html>
  );
}
