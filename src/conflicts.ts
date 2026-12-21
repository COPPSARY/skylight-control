import { call, type Service } from "./api";

/** Confirmation for replacing (or restoring) a vendor service that handles the same keys as Armourless. */
export function replaceConfirm(svc: Service, say: (t: string, e?: boolean) => void, done: () => void) {
  const replacing = svc.state === "Running";
  return {
    title: replacing ? "Use Armourless hotkeys and popups?" : "Restore ASUS hotkeys and popups?",
    body: replacing
      ? "Armourless shows mic, keyboard, fan and charger popups. Windows will ask to stop ASUS Optimization and set it to Manual. Keep Armourless running for these keys. ASUS-only shortcuts like the touchpad toggle may stop working. You can restore ASUS here."
      : "Windows will ask to restart ASUS Optimization and set it to Automatic. ASUS popups may appear alongside Armourless again.",
    action: replacing ? "Use Armourless" : "Restore ASUS",
    run: async () => {
      say(replacing ? "Replacing… approve the Windows prompt" : "Restoring… approve the Windows prompt");
      try {
        await call("change_service", { id: svc.id, action: replacing ? "replace" : "restore", confirmed: true });
        say(replacing ? "Armourless now handles your laptop keys." : `${svc.title} restored.`);
      } catch (e) {
        say(String(e), true);
      }
      done();
    },
  };
}
