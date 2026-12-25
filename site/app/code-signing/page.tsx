import Link from "next/link";
import { PageHead } from "@/components/page-head";
import { release, repo } from "@/lib/site";

export const metadata = { title: "Code signing policy" };

export default function CodeSigning() {
  return (
    <main>
      <PageHead title="Code signing policy" lead="The installer has no Windows publisher signature. The project is seeking support from the SignPath Foundation. Approval has not been granted." />
      <section className="policy container-page">
        <h2>What you can verify today</h2>
        <p>Compare the installer’s SHA-256 hash with the value on the <Link href="/download">download page</Link> and the <a href={repo + "/releases"}>GitHub release</a>. A matching hash identifies the file. It does not certify the publisher.</p>
        <p>Skylight Control {release.version} uses a project key to verify in-app updates. That signature is separate from a Windows publisher certificate.</p>
        <h2>Proposed signing provider</h2>
        <p>If approved, releases signed through the program will carry this attribution:</p>
        <blockquote>Free code signing provided by <a href="https://about.signpath.io/">SignPath.io</a>, certificate by <a href="https://signpath.org/">SignPath Foundation</a></blockquote>
        <h2>Who reviews each release?</h2>
        <p>Skylight Control is maintained by COPPSARY. <a href="https://github.com/nithkidd">@nithkidd</a> is the sole author with direct commit access, reviewer of outside contributions and release approver. The same person holds all three roles.</p>
        <p>External changes require review before merging. The maintainer must use multi-factor authentication for GitHub and SignPath and manually approve each signing request after reviewing the source revision, build scripts and artifacts.</p>
        <h2>Build and distribution</h2>
        <p>The <a href={repo + "/actions/workflows/native.yml"}>Windows build workflow</a> builds from source on GitHub Actions. Only binaries of the app from reviewed builds are eligible for signing. Published downloads come from GitHub Releases.</p>
        <p>Read the <Link href="/privacy">privacy policy</Link> for details about local settings, network requests and third-party services.</p>
      </section>
    </main>
  );
}
