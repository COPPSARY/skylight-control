import { call, type Service } from "./api";

/** Confirmation for replacing (or restoring) a vendor service that handles the same keys as Armourless. */
export function replaceConfirm(svc: Service, say: (t: string, e?: boolean) => void, done: () => void) {
  const replacing = svc.state === "Running";
  return {
    title: replacing ? `Stop ${svc.title} completely?` : `Restore ${svc.title}?`,
    body: replacing
      ? `Not needed: Armourless already works alongside it, and follows it on the keys you both use. Stopping it hands ${svc.replaces} to Armourless, but also turns off every other key it handles, like the touchpad toggle. It stays off after restarts until you Restore it.`
      : "The vendor service starts again and returns after restarts. Keys may act twice again. Windows will ask for administrator approval.",
    action: replacing ? "Stop it" : "Restore",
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
