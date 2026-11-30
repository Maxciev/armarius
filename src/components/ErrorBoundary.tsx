import { Component, type ErrorInfo, type ReactNode } from "react";
import i18n from "i18next";
import { reportProblem } from "../report";

interface Props {
  children: ReactNode;
  /** Leaves the page that failed (absent around the whole app: there is nowhere else to go). */
  onBack?: () => void;
}

interface State {
  error: Error | null;
}

/**
 * A page that fails while it is drawn shows this message instead of taking the whole window
 * down with it. The library on disk is not involved: only the display stopped.
 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("page failed", error, info.componentStack);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const back = this.props.onBack;
    return (
      <section className="panel crash" role="alert">
        <h2>{i18n.t("crash.title")}</h2>
        <p>{i18n.t("crash.text")}</p>
        <p className="muted small" dir="ltr">
          {error.name}: {error.message}
        </p>
        <div className="folder-actions">
          {back ? (
            <button
              type="button"
              className="primary"
              onClick={() => {
                this.setState({ error: null });
                back();
              }}
            >
              {i18n.t("crash.back")}
            </button>
          ) : null}
          <button type="button" className="secondary" onClick={() => window.location.reload()}>
            {i18n.t("crash.reload")}
          </button>
          <button type="button" className="link" onClick={() => void reportProblem(i18n.t, `${error.name}: ${error.message}`)}>
            {i18n.t("crash.report")}
          </button>
        </div>
      </section>
    );
  }
}
