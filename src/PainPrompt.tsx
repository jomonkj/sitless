import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

const SCORES = Array.from({ length: 11 }, (_, i) => i);

/** Daily check-in, opened by Rust after the first taken break of the day. */
export default function PainPrompt() {
  const [error, setError] = useState<string | null>(null);

  // `null` is "Not today". Rust saves the answer and closes this window.
  const answer = (score: number | null) => {
    invoke("answer_pain", { score }).catch((e) => setError(String(e)));
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") answer(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <main className="sheet pain">
      <p className="pain-kicker">Break done · Daily check-in</p>
      <h1 id="pain-q">How is your back today?</h1>
      <div className="pain-scale" role="group" aria-labelledby="pain-q" aria-describedby="pain-ends">
        {SCORES.map((n) => (
          <button key={n} type="button" className="pain-score num" aria-label={`Pain ${n} of 10`} onClick={() => answer(n)}>
            {n}
          </button>
        ))}
      </div>
      <div id="pain-ends" className="pain-ends">
        <span>0 = No pain</span>
        <span>10 = Worst pain</span>
      </div>
      {error && (
        <p className="pain-error" role="alert">
          Could not save: {error}
        </p>
      )}
      <div className="pain-actions">
        <button type="button" className="text-button" onClick={() => answer(null)}>
          Not today
        </button>
      </div>
    </main>
  );
}
