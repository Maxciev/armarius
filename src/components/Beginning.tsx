// What an empty page says (session 52 of the audit): in one sentence what comes there, and the one
// button that begins it. The pages of series, authors, tags and shelves, the Library and the E-reader.

export function Beginning({ said, action }: { said: string; action?: { label: string; run: () => void; disabled?: boolean } }) {
  return (
    <div className="beginning">
      <p>{said}</p>
      {action ? (
        <button type="button" className="primary" onClick={action.run} disabled={action.disabled}>
          {action.label}
        </button>
      ) : null}
    </div>
  );
}
