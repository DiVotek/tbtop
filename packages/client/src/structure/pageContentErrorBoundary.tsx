/**
 * Catches React render crashes in the page content tree (e.g. an invalid
 * server-authored structure node) so the surrounding shell — sidebar, topbar
 * — stays interactive instead of the whole layout going white. Error
 * boundaries must be class components; PageContentErrorBoundary takes the
 * translate function as a prop so it can still read i18n messages despite
 * not being able to call hooks itself.
 */
import { Component, type Key, type ReactNode, useEffect } from "react";
import { useTranslation } from "../i18n/i18n";
import { Button } from "../ui/button";

interface BoundaryProps {
	t: (key: string, fallback?: string) => string;
	children: ReactNode;
}

interface BoundaryState {
	error: Error | null;
}

class ErrorBoundaryBase extends Component<BoundaryProps, BoundaryState> {
	override state: BoundaryState = { error: null };

	static getDerivedStateFromError(error: Error): BoundaryState {
		return { error };
	}

	override render(): ReactNode {
		const { error } = this.state;
		if (!error) {
			return this.props.children;
		}
		return <PageContentErrorPanel error={error} t={this.props.t} />;
	}
}

/**
 * The page-content error screen. Shared by the boundary (render-time crashes)
 * and by AdminPage (materialize-time throws, which happen in AdminPage's own
 * render and so pass the boundary by). `page-content-error-boundary` is the
 * single testid for this screen regardless of which path produced it.
 * Showing it reports the error (reportCaught), so a caught crash reaches an
 * error tracker the host loads as an uncaught one would.
 */
export function PageContentErrorPanel({
	error,
	t,
}: {
	error: Error;
	t: (key: string, fallback?: string) => string;
}) {
	useEffect(() => reportCaught(error), [error]);
	return (
		<div
			className="rounded-surface-lg border border-destructive/50 bg-destructive/5 p-6"
			data-testid="page-content-error-boundary"
		>
			<h2 className="text-base font-semibold text-destructive-text">
				{t("state.error", "Something went wrong")}
			</h2>
			<p className="mt-2 text-sm text-muted-foreground">{error.message}</p>
			<Button
				variant="outline"
				size="sm"
				className="mt-4"
				onClick={() => window.location.reload()}
				data-testid="page-content-error-reload"
			>
				{t("state.reload", "Reload")}
			</Button>
		</div>
	);
}

/** Functional wrapper so the class boundary can still read i18n via the hook. */
export function PageContentErrorBoundary({
	children,
	resetKey,
}: {
	children: ReactNode;
	resetKey: Key;
}) {
	const t = useTranslation();
	return (
		<ErrorBoundaryBase key={resetKey} t={t}>
			{children}
		</ErrorBoundaryBase>
	);
}

/**
 * Hands a crash the admin caught to the window's error handlers
 * (`window.reportError`): an error tracker the host loads in a client plugin,
 * such as Sentry's global handler, sees it as it sees an uncaught error.
 * Without such a tracker the browser logs it to the console.
 */
export function reportCaught(error: Error): void {
	if (typeof window !== "undefined" && typeof window.reportError === "function") {
		window.reportError(error);
	}
}
