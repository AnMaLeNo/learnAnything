import { Component, type ErrorInfo, type ReactNode } from "react";

type SafeguardProps = { fallback: ReactNode; children: ReactNode };

/** Ce qui casse à l'affichage ne vide pas toute la page : à sa place, `fallback`. */
export class Safeguard extends Component<SafeguardProps, { isBroken: boolean }> {
  override state = { isBroken: false };

  static getDerivedStateFromError() {
    return { isBroken: true };
  }

  override componentDidCatch(error: Error, { componentStack }: ErrorInfo) {
    console.error(error, componentStack);
  }

  override render() {
    return this.state.isBroken ? this.props.fallback : this.props.children;
  }
}
