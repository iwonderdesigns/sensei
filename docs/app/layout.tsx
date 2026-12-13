import type { Metadata, Viewport } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: {
    default: "Sensei — recording, secrets, notes, and agent memory",
    template: "%s — Sensei",
  },
  description:
    "Sensei records macOS audio into a WAV, keeps files and text in 1Password, keeps markdown notes in Notion, and gives agents searchable local memory.",
};

export const viewport: Viewport = {
  themeColor: "#14283b",
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
