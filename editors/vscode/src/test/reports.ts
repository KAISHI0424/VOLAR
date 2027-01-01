// T3930: what the results page reports, for the tests that wait for it.

import type { ResultsPanel, ResultsReport } from "../panels/results";

type Of<T extends ResultsReport["type"]> = Extract<ResultsReport, { type: T }>;

/**
 * The page's next report of kind `type`. A "drawn" one is of a drawing that
 * the panel asks for after this call: a slow machine reports the one before
 * only then, and a test would take it for its own step's.
 */
export function nextReport<T extends ResultsReport["type"]>(results: ResultsPanel, type: T): Promise<Of<T>> {
  const before = results.drawings;
  return new Promise((resolve) => {
    const d = results.onDidReport((r) => {
      if (r.type === type && (r.type !== "drawn" || r.drawing > before)) {
        d.dispose();
        resolve(r as Of<T>);
      }
    });
  });
}
