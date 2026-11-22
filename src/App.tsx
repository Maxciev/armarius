import "./App.css";

const NAV = [
  { label: "Bibliothèque", active: true },
  { label: "Séries" },
  { label: "Auteurs" },
  { label: "À ranger" },
  { label: "Livres manquants" },
  { label: "Doublons" },
];

function App() {
  return (
    <div className="app">
      <nav className="sidebar" aria-label="Navigation principale">
        <div className="brand">
          <svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="M4 19V5a1 1 0 0 1 1-1h3v16H5a1 1 0 0 1-1-1z" />
            <path d="M8 4h4v16H8" />
            <path d="M14.5 5.2l3.2-.8 3.3 14.6-3.2.8z" />
          </svg>
          <span>Librarian</span>
        </div>
        <ul className="nav">
          {NAV.map((item) => (
            <li key={item.label}>
              <button type="button" className={item.active ? "nav-item active" : "nav-item"} disabled={!item.active}>
                {item.label}
              </button>
            </li>
          ))}
        </ul>
      </nav>

      <main className="content">
        <header>
          <h1>Bibliothèque</h1>
          <p className="muted">Aucune bibliothèque ouverte.</p>
        </header>

        <section className="empty">
          <h2>Commencez par votre bibliothèque</h2>
          <p className="muted">
            Librarian lit votre bibliothèque calibre sans rien y modifier : les livres, les séries, les couvertures.
          </p>
          <button type="button" className="primary" disabled>
            Ouvrir une bibliothèque calibre
          </button>
          <p className="hint">Bientôt disponible.</p>
        </section>
      </main>
    </div>
  );
}

export default App;
