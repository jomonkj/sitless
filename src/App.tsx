import { formatCountdown, useViewState } from "./viewState";

function PauseScreen() {
  const view = useViewState();
  const left = view?.breakSecondsLeft ?? null;
  return (
    <main className="pause" aria-live="polite">
      <h1>Break time</h1>
      <p>Stand up, stretch and walk around.</p>
      <p className="countdown" aria-label="Time left in this break">
        {left === null ? "" : formatCountdown(left)}
      </p>
    </main>
  );
}

export default function App() {
  if (window.location.hash.startsWith("#/pause")) {
    return <PauseScreen />;
  }
  return null;
}
