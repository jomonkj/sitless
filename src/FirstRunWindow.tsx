import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  type FirstRunView,
  finishFirstRun,
  firstBreakMessage,
  getFirstRun,
  presetLabel,
  presetNote,
} from "./firstRun";
import "./FirstRunWindow.css";

/** The warning signs that need a doctor, as in the spec and README. */
const WARNING_SIGNS = [
  "Pain that goes down one or both legs",
  "Numbness or weakness in your legs",
  "Numbness around your bottom or genitals",
  "New problems when you pass urine or stool",
  "Pain that gets worse each week",
];

function Logo() {
  return (
    <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="12" cy="5" r="2" />
      <path d="M12 7v6l-3 7" />
      <path d="M12 13l3 7" />
      <path d="M8 10h8" />
    </svg>
  );
}

/** Shown once, before the first reminder. Nothing counts down until Start. */
export default function FirstRunWindow() {
  const [view, setView] = useState<FirstRunView | null>(null);
  const [preset, setPreset] = useState(0);
  const [login, setLogin] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [done, setDone] = useState<string | null>(null);
  const closeRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    getFirstRun().then((v) => {
      setView(v);
      setPreset(v.selected);
      setLogin(v.startAtLogin);
    });
  }, []);

  useEffect(() => {
    if (done) closeRef.current?.focus();
  }, [done]);

  const start = async () => {
    setBusy(true);
    setError("");
    try {
      const minutes = await finishFirstRun(preset, login);
      setDone(firstBreakMessage(minutes));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="first-run">
      <header className="fr-head">
        <div className="fr-brand">
          <Logo />
          Sitless
        </div>
        <h1>Sit less. Move more. Feel the difference.</h1>
        <p className="fr-lead">Sitless tells you when to stand up and shows you a short, gentle movement for each break.</p>
      </header>
      <main className="fr-body">
        <section className="fr-col" aria-labelledby="fr-before">
          <h2 id="fr-before">Before you start</h2>
          <p className="fr-disclaimer" role="note">
            Sitless is not medical advice. It does not find the cause of back pain. Ask a doctor or physiotherapist
            about your pain.
          </p>
          <h3 id="fr-signs">See a doctor soon if you have:</h3>
          <ul className="fr-signs" aria-labelledby="fr-signs">
            {WARNING_SIGNS.map((s) => (
              <li key={s}>{s}</li>
            ))}
          </ul>
        </section>
        <section className="fr-col" aria-labelledby="fr-schedule">
          <h2 id="fr-schedule">Your break schedule</h2>
          <fieldset className="fr-presets" disabled={done !== null}>
            <legend className="visually-hidden">Break schedule</legend>
            {view?.presets.map((p, i) => (
              <label key={i} className="fr-preset">
                <input
                  type="radio"
                  name="preset"
                  value={i}
                  checked={preset === i}
                  onChange={() => setPreset(i)}
                />
                <span className="fr-dot" aria-hidden="true" />
                <span className="fr-preset-text">
                  <span className="fr-preset-label">{presetLabel(p)}</span>
                  <span className="fr-preset-note">{presetNote(p)}</span>
                </span>
              </label>
            ))}
          </fieldset>
          <div className="fr-login">
            <span id="fr-login-label">Start at login</span>
            <button
              type="button"
              role="switch"
              className="switch"
              aria-checked={login}
              aria-labelledby="fr-login-label"
              disabled={done !== null}
              onClick={() => setLogin(!login)}
            >
              <span className="knob" />
            </button>
          </div>
        </section>
      </main>
      <footer className="fr-foot">
        <div className="fr-later" role="status" aria-live="polite">
          {done ?? (error || "You can change all of this later in Settings.")}
        </div>
        {done ? (
          <button ref={closeRef} type="button" className="fr-primary" onClick={() => getCurrentWindow().close()}>
            Close
          </button>
        ) : (
          <button type="button" className="fr-primary" disabled={!view || busy} onClick={start}>
            I understand, start
          </button>
        )}
      </footer>
    </div>
  );
}
