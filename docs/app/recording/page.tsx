import type { Metadata } from "next";
import { Keys, Prompt, Shell, Shot, Term } from "../components";

export const metadata: Metadata = { title: "Recording" };

const keys: [string, string][] = [
  ["?", "Show every shortcut"],
  ["n", "Choose sources and an optional name, then start"],
  ["s", "While recording, stop and save the WAV. Otherwise create or read a summary"],
  ["t", "Transcribe the selected WAV, or open its transcript"],
  ["c", "Copy the open transcript or summary"],
  ["p", "Copy the open transcript without timestamps"],
  ["e", "Rename the selected recording (display name only)"],
  ["a", "Add or update a metadata key and value"],
  ["i", "Import a WAV by path, without copying it"],
  ["d", "Move the audio to Trash (macOS) and remove it from the library, after you press y"],
  ["r", "Refresh the library"],
  ["↑↓  j k", "Select a recording"],
  ["q", "Quit. While recording, confirm stopping and saving first"],
];

export default function RecordingPage() {
  return (
    <Shell current="recording" title="Recording">
      <p>
        Sensei captures system playback, microphone input, or both into one stereo 48 kHz WAV, and
        transcribes it on your computer. No account, cloud service, or virtual audio driver is required.
        Open the workspace with <code>sensei</code>. The Recording tab is selected first.
      </p>
      <p>
        Recording supports macOS 15 or newer. Windows and Linux recording is experimental. See{" "}
        <a href="#permissions">platform requirements</a>.
      </p>
      <Shot
        src="/recording/library.png"
        alt="The Recording tab with Weekly standup selected and its metadata on the right"
        caption="Names live in the catalog, not in the file name. Metadata is on the right."
      />

      <h2>Start a recording</h2>
      <p>
        Press <code>n</code>. Pick a source, optionally name it, and press Enter. Tab moves to the name
        field. <code>1</code>, <code>2</code>, or <code>3</code> starts that source immediately. Press{" "}
        <code>t</code> in the picker to turn on live transcription for this take (macOS only). Press <code>s</code> to
        stop. Capture keeps running while you browse or switch to Secrets, and the header clock stays
        visible on either tab.
      </p>
      <Shot
        src="/recording/sources.png"
        alt="The new-recording dialog offering system audio plus microphone, system audio, or microphone"
        caption="System audio and the microphone are mixed into one file."
      />
      <Shot
        src="/recording/capture.png"
        alt="A recording in progress, with a red REC clock above the library"
        caption="The banner stays up until you stop. s saves the WAV."
      />

      <h2>Transcription</h2>
      <p>
        Select a saved WAV and press <code>t</code>. When it finishes, press <code>t</code> again to read
        the timestamped transcript. Press <code>c</code> to copy it with timestamps, or <code>p</code> for
        plain text. Each transcript is also saved as a note in the encrypted catalog.
      </p>
      <p>
        On macOS, Sensei uses Apple&apos;s on-device Speech framework. It needs macOS 26 or later, and the
        first request may download an Apple speech model for your system language. Saved transcripts stay
        readable without it.
      </p>
      <p>
        On Windows and Linux, install a recent{" "}
        <a href="https://github.com/ggml-org/whisper.cpp">whisper.cpp</a> build with{" "}
        <code>whisper-cli</code> on your PATH. Download a GGML model and set{" "}
        <code>SENSEI_WHISPER_MODEL</code> to its full path before starting Sensei. Sensei does not
        download a model for you.
      </p>
      <Term
        lines={[
          'export SENSEI_WHISPER_MODEL="$HOME/models/ggml-base.bin"',
          { c: "PowerShell" },
          '$env:SENSEI_WHISPER_MODEL = "$HOME\\models\\ggml-base.bin"',
        ]}
      />
      <Shot
        src="/recording/transcript.png"
        alt="A transcript dialog with timestamped lines from Weekly standup"
        caption="Timestamps stay with the text. c copies the whole transcript."
      />

      <h2 id="summaries">Summaries</h2>
      <p>
        Select a transcribed recording and press <code>s</code> while nothing is recording. Sensei shows
        which agent will receive the transcript. Press <code>y</code> to send it. The agent may use a
        cloud service. Press <code>s</code> again later to read the saved summary without calling the
        agent, and <code>c</code> to copy it.
      </p>
      <Shot
        src="/recording/summary.png"
        alt="A summary dialog for Weekly standup with three bullet points"
        caption="Summaries are saved in the encrypted catalog. c copies the summary."
      />
      <p>
        To choose the agent, open <strong>Settings → Agents → Summarize transcripts</strong> and press
        Space to cycle through your enabled agents or <strong>Use default</strong>. Changes save
        immediately.
      </p>
      <p>
        If you have <a href="/notes">connected Notion</a>, Sensei also adds the summary as a separate note
        in your default Notes connection. Without a connection, or if that step fails, the summary stays
        local. Replacing the transcript or deleting the recording removes the local summary. Copies in
        Notion stay.
      </p>

      <h2>Library</h2>
      <Keys rows={keys} />
      <p>
        Successes show as a toast. Warnings and errors stay until the next action. A failed recording
        leaves a banner in place of the clock; press <code>n</code> to try again or <code>x</code> to
        dismiss it. Below 84 columns the panes stack. Below 60×16 the workspace asks you to resize.
      </p>

      <h2>Where files go</h2>
      <p>
        New recordings are saved in <code>~/.config/sensei/recordings</code>. To use another folder, create{" "}
        <code>~/.config/sensei/config.toml</code>:
      </p>
      <Term
        lines={[{ c: "~/.config/sensei/config.toml" }, { out: 'recordings_dir = "~/Audio Recordings"' }]}
      />
      <p>
        Set <code>SENSEI_CONFIG</code> to point at a different settings file. Press <code>r</code> to pick
        up the change. <code>sensei record --output</code> still overrides the destination for one
        recording.
      </p>

      <h2>Catalog</h2>
      <p>
        The catalog is <code>~/.config/sensei/sensei.db</code>. SQLCipher encrypts it, including paths,
        metadata, and transcripts. The audio files themselves are not encrypted. The key is stored in the
        macOS Keychain, Windows Credential Manager, or Linux Secret Service. On a headless Linux machine
        without Secret Service, set <code>SENSEI_CATALOG_KEY</code> to 64 hex characters before the first
        open, and use the same key every time.
      </p>
      <Term
        lines={[
          "sensei key export sensei-catalog.key",
          "sensei key import sensei-catalog.key",
        ]}
      />
      <p>
        Close Sensei before copying the database. The export is an unencrypted key file. Anyone with the
        key and the catalog can read it. <code>key import --replace</code> replaces a stored key only
        after checking that it unlocks the database on disk.
      </p>

      <h2>From the command line</h2>
      <Term
        lines={[
          "sensei record",
          "sensei record --source system",
          "sensei record --source mic --duration 5m",
          'sensei record --name "Weekly standup" --live-transcription   # macOS only',
          "sensei devices",
          "sensei record --input-device '<ID from devices>' --output ~/Desktop/session.wav",
        ]}
      />
      <ul>
        <li>The default source is both, mixed to one stereo 48 kHz 16-bit WAV.</li>
        <li>
          The default file name is <code>sensei-YYYY-MM-DD-HHMMSS.wav</code>. A timestamp collision gets
          a numeric suffix.
        </li>
        <li>Each recording stops after at most six hours. A minute of audio is about 11.5 MB.</li>
        <li>Ctrl+C stops capture, drains queued audio, and finalizes the WAV.</li>
      </ul>

      <h2 id="permissions">Platform requirements</h2>
      <h3>macOS</h3>
      <p>
        The first recording may ask for system audio and microphone access. Allow only what you intend to
        use. If access fails, open <strong>System Settings → Privacy &amp; Security</strong> and allow
        sensei, or the terminal launching it, under Screen &amp; System Audio Recording and Microphone.
        Restart the terminal, then try again. System capture permission is required even for microphone-only
        recording. Protected or DRM playback may not be capturable. Use headphones with both sources so the
        microphone does not also pick up the speakers.
      </p>
      <h3>Windows (experimental)</h3>
      <p>
        Sensei records the default playback device with WASAPI loopback. To record your voice, allow
        microphone access for desktop apps in Windows privacy settings. Surround devices are recorded from
        the front left and right channels only.
      </p>
      <h3>Linux (experimental)</h3>
      <p>
        Recording needs a running PulseAudio or PipeWire-Pulse session, with <code>pactl</code> and{" "}
        <code>parec</code> on your PATH. On Debian or Ubuntu, install <code>pulseaudio-utils</code>. System
        audio is captured from the default output&apos;s monitor. Timing is estimated from the audio
        stream, so device latency can affect sync between the two sources.
      </p>
      <p>
        On every platform, use <code>sensei devices</code> to list microphone IDs, and restart capture
        after changing the default playback device.
      </p>
      <Prompt command="sensei record" />
    </Shell>
  );
}
