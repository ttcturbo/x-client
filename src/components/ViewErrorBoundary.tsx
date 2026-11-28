import { Component, type ReactNode } from 'react';

type Props = {
  /** Optional; nothing is shown when a background piece like the 3D player fails */
  fallback?: ReactNode | null;
  children: ReactNode;
};

type State = { error: Error | null };

/**
 * Catches a page that throws while rendering, or a lazy chunk that fails to load
 * (likely right after a self-update swaps the exe), so the rest of the launcher keeps working.
 * The page area remounts on navigation, which clears the error.
 */
export class ViewErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error) {
    console.error('[X Client] view crashed:', error);
  }

  render() {
    if (!this.state.error) return this.props.children;
    if (this.props.fallback !== undefined) return this.props.fallback;
    return (
      <div className="view-error" role="alert">
        <p>This page hit an error and couldn't load.</p>
        <p className="view-error-detail">{this.state.error.message}</p>
        <button type="button" className="btn btn-primary" onClick={() => window.location.reload()}>
          Reload
        </button>
      </div>
    );
  }
}
