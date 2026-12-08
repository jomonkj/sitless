import HistoryWindow from "./HistoryWindow";
import PainPrompt from "./PainPrompt";
import SettingsWindow from "./SettingsWindow";
import { type ExerciseView, formatCountdown, useViewState } from "./viewState";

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

function ExercisePanel({ exercise }: { exercise: ExerciseView }) {
  return (
    <section className="exercise" aria-labelledby="exercise-name">
      <p className="kicker">Stand up</p>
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

function PauseScreen({ main }: { main: boolean }) {
  const view = useViewState();
  const left = view?.breakSecondsLeft ?? null;
  const total = view?.breakSecondsTotal ?? null;
  const exercise = view?.exercise ?? null;
  if (main && exercise) {
    return (
      <main className="pause pause-main">
        <header className="brand">Sitless · Break time</header>
        <div className="pause-body">
          <ExercisePanel exercise={exercise} />
          <CountdownRing left={left} total={total} />
        </div>
        <footer className="muted">This screen closes on its own when the timer ends.</footer>
      </main>
    );
  }
  return (
    <main className="pause pause-other">
      <h1>Break time</h1>
      <CountdownRing left={left} total={total} />
    </main>
  );
}

export default function App() {
  const hash = window.location.hash;
  if (hash.startsWith("#/pause")) {
    return <PauseScreen main={isMainScreen(hash)} />;
  }
  if (hash.startsWith("#/pain")) return <PainPrompt />;
  if (hash.startsWith("#/history")) return <HistoryWindow />;
  if (hash.startsWith("#/settings")) return <SettingsWindow />;
  return null;
}
