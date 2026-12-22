import { PageHead } from "@/components/page-head";

export const metadata = { title: "Privacy policy" };

export default function Privacy() {
  return (
    <main>
      <PageHead title="Privacy policy" lead="Armourless works without an account. The desktop app includes no advertising, usage analytics or automatic crash reporting." />
      <section className="policy container-page">
        <h2>On your laptop</h2>
        <p>Armourless reads device information such as model, temperature, fan speeds, battery condition and power status to display controls and apply your preferences. It reads the microphone’s mute state without recording audio. Sensor readings, installed driver details and settings stay on your computer.</p>
        <p>Preferences are stored in <code>%APPDATA%\Armourless\settings.json</code>. Run on startup uses your Windows account’s startup registry entry. Turn it off in the tray menu or Details. To remove saved preferences, quit Armourless and delete the settings file. Uninstalling does not reset hardware settings.</p>
        <h2>Update checks and support</h2>
        <p>Opening the panel can request a release manifest from GitHub. Successful checks are cached for six hours while the app runs. Downloading the update requires your confirmation. These requests do not include your hardware readings or settings.</p>
        <p>Development builds with an Updates pane check ASUS support at startup when due, daily and after wake if overdue. The request includes your ASUS model code and a Windows version identifier. You can turn off automatic checks and notifications in Updates. Downloads start only when you choose a file.</p>
        <p>These builds keep the last successful catalog and accessory profile backups in <code>%LOCALAPPDATA%\com.nithkidd.armourless</code>. You can remove <code>asus-v1.json</code> and the <code>profiles</code> folder after quitting Armourless.</p>
        <p>Opening an ASUS support link sends the relevant model code in the page address to ASUS. Your browser and the receiving service handle that request. See the <a href="https://www.asus.com/terms_of_use_notice_privacy_policy/privacy_policy/">ASUS privacy policy</a>.</p>
        <h2>Website and downloads</h2>
        <p>Vercel hosts this website. GitHub hosts the source, release files and issue tracker. Hosting services can receive your IP address, requested URL, request time and browser or app information. See the <a href="https://vercel.com/legal/privacy-policy">Vercel privacy policy</a> and <a href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">GitHub privacy statement</a>.</p>
        <p>GitHub issues are public. Remove serial numbers, usernames and private information from screenshots and logs before posting. For privacy questions, contact <a href="https://github.com/nithkidd">the maintainer</a>.</p>
      </section>
    </main>
  );
}
