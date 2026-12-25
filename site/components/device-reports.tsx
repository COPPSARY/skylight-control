"use client";

import { useState } from "react";
import { ArrowUpRight } from "lucide-react";
import { repo, supportedDevice } from "@/lib/site";

import { ModelPicker } from "./model-picker";

export function DeviceReports() {
  const [device, setDevice] = useState("");
  const known = device === supportedDevice;
  const other = device === "other";
  const model = other ? "Other ASUS laptop" : device;
  const search = new URLSearchParams({
    q: other ? 'is:issue in:title "Compatibility"' : `is:issue "${known ? "GU604VI" : model}"`,
  });
  const draft = new URLSearchParams({
    title: `Compatibility report — ${model}`,
    body: [
      "<!-- Replace the prompts before posting. Omit serial numbers and personal details. -->",
      `**Laptop** — ${other ? "[laptop name]" : model}`,
      `**Model code** — ${known ? "GU604VI" : "[exact code from System Information]"}`,
      "**Windows version** — ",
      "**Skylight Control version** — ",
      "",
      "### What worked",
      "",
      "### What failed or was missing",
      "",
      "### Controls I did not test",
    ].join("\n"),
  });

  return (
    <section className="container-page grid gap-8 border-t border-line py-14 md:grid-cols-2 md:gap-16">
      <div>
        <h2 className="text-3xl">Community reports</h2>
        <p className="mt-4 max-w-md text-muted">Choose a laptop to find reports from other owners or share your results. Models in the same series can have different hardware.</p>
        <p className="mt-3 max-w-md text-muted">For your exact code, look under System Model in Windows System Information or open Details in the app.</p>
      </div>
      <div>
        <ModelPicker value={device} onChange={setDevice} />
        <p role="status" className="mt-3 text-sm text-muted">
          {!device ? "Only models marked as confirmed have been verified by the project."
            : known ? "Confirmed on Windows 11 x64. All listed controls work on this model."
            : "Unverified. Community reports can help you check your exact model code."}
        </p>
        {device && (
          <>
            <div className="mt-5 flex flex-wrap items-center gap-x-5 gap-y-2">
              <a className="btn-primary" href={`${repo}/issues?${search}`}>Find reports <ArrowUpRight size={16} /></a>
              <a className="link min-h-11" href={`${repo}/issues/new?${draft}`}>Share your results <ArrowUpRight size={16} /></a>
            </div>
            <p className="mt-3 text-sm text-muted">Review the draft on GitHub before posting. Reports are public. Leave out serial numbers and personal details.</p>
          </>
        )}
      </div>
    </section>
  );
}
