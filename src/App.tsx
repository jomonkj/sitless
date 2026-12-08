import FirstRunWindow from "./FirstRunWindow";
import HistoryWindow from "./HistoryWindow";
import PainPrompt from "./PainPrompt";
import SettingsWindow from "./SettingsWindow";
import { type ExerciseView, formatCountdown, sendAction, useViewState } from "./viewState";

const RING_R = 170;
const RING_LEN = 2 * Math.PI * RING_R;

/** `#/pause?main=1` on the main monitor, `main=0` on the others. */
function isMainScreen(hash: string): boolean {
  const query = hash.split("?")[1] ?? "";
  return new URLSearchParams(query).get("main") !== "0";
}

function CountdownRing({ left, total }: { left: number | null; total: number | null }) {
  const done = left !== null && total ? 1 - left / total : 0;
  return (
    <div className="ring">
      <svg viewBox="0 0 380 380" aria-hidden="true">
        <circle className="ring-track" cx="190" cy="190" r={RING_R} />
        <circle
          className="ring-fill"
          cx="190"
          cy="190"
          r={RING_R}
          strokeDasharray={RING_LEN}
          strokeDashoffset={RING_LEN * done}
          transform="rotate(-90 190 190)"
        />
      </svg>
      <div className="ring-text">
        <div className="countdown" role="timer" aria-live="off" aria-label="Time left in this break">
          {left === null ? "" : formatCountdown(left)}
        </div>
        <div className="muted">left in this break</div>
      </div>
    </div>
  );
}

function ExercisePanel({ exercise, long }: { exercise: ExerciseView; long: boolean }) {
  return (
    <section className="exercise" aria-labelledby="exercise-name">
      <p className="kicker">{long ? "Long break" : "Stand up"}</p>
      <h1 id="exercise-name">{exercise.name}</h1>
      <p className="why">{exercise.why}</p>
      <ol className="steps">
        {exercise.steps.map((step, i) => (
          <li key={i}>
            <span className="step-no" aria-hidden="true">
              {i + 1}
            </span>
            <span>{step}</span>
          </li>
        ))}
      </ol>
      <p className="safety" role="note">
        {exercise.safety}
      </p>
    </section>
  );
}

function BreakControls({ snoozeUsed, skipArmed }: { snoozeUsed: boolean; skipArmed: boolean }) {
  return (
    <div className="controls">
      <button type="button" disabled={snoozeUsed} onClick={() => sendAction("snooze")}>
        {snoozeUsed ? "Snooze used" : "Snooze 5 min"}
      </button>
      <button
        type="button"
        className={skipArmed ? "danger" : undefined}
        onClick={() => sendAction("skip")}
      >
        {skipArmed ? "Press again to skip" : "Skip break"}
      </button>
    </div>
  );
}

function PauseScreen({ main }: { main: boolean }) {
  const view = useViewState();
  const left = view?.breakSecondsLeft ?? null;
  const total = view?.breakSecondsTotal ?? null;
  const exercise = view?.exercise ?? null;
  const long = view?.breakKind === "long";
  if (main && exercise) {
    return (
      <main className="pause pause-main">
        <header className="brand">{long ? "Sitless · Long break" : "Sitless · Break time"}</header>
        <div className="pause-body">
          <ExercisePanel exercise={exercise} long={long} />
          <CountdownRing left={left} total={total} />
        </div>
        <footer className="pause-footer">
          <span className="muted">This screen closes on its own when the timer ends.</span>
          <BreakControls snoozeUsed={view?.snoozeUsed ?? false} skipArmed={view?.skipArmed ?? false} />
        </footer>
      </main>
    );
  }
  return (
    <main className="pause pause-other">
      <h1>{long ? "Long break" : "Break time"}</h1>
      <CountdownRing left={left} total={total} />
    </main>
  );
}

/** Small corner notice 60 s before a break. */
function WarningScreen() {
  const view = useViewState();
  const left = view?.secondsToBreak ?? null;
  return (
    <main className="warning" role="alertdialog" aria-labelledby="warning-title">
      <p id="warning-title" className="warning-title">
        Break in {left === null ? "" : formatCountdown(left)}
      </p>
      <p className="warning-next">
        Next: <strong>{view?.nextExercise ?? ""}</strong>
      </p>
      <div className="controls">
        <button type="button" className="primary" onClick={() => sendAction("takeBreakNow")}>
          Start now
        </button>
        <button type="button" onClick={() => sendAction("dismissWarning")}>
          OK
        </button>
      </div>
    </main>
  );
}

export default function App() {
  const hash = window.location.hash;
  if (hash.startsWith("#/pause")) {
    return <PauseScreen main={isMainScreen(hash)} />;
  }
  if (hash.startsWith("#/warning")) {
    return <WarningScreen />;
  }
  if (hash.startsWith("#/pain")) return <PainPrompt />;
  if (hash.startsWith("#/history")) return <HistoryWindow />;
  if (hash.startsWith("#/settings")) return <SettingsWindow />;
  if (hash.startsWith("#/first-run")) return <FirstRunWindow />;
  return null;
}
