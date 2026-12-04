import { createContext, type ReactNode, useContext } from "react";

/**
 * The app's IANA time zone (`config('app.timezone')` on the server). The
 * panel has no zone of its own: datetime cells and the datetime field show,
 * and the field reads, wall clocks in this zone. Unset, the browser's zone.
 */
const AppTimeZoneContext = createContext<string | undefined>(undefined);

interface AppTimeZoneProviderProps {
	timeZone: string | undefined;
	children: ReactNode;
}

export function AppTimeZoneProvider({ timeZone, children }: AppTimeZoneProviderProps) {
	return (
		<AppTimeZoneContext.Provider value={usableTimeZone(timeZone)}>
			{children}
		</AppTimeZoneContext.Provider>
	);
}

export function useAppTimeZone(): string | undefined {
	return useContext(AppTimeZoneContext);
}

/** A zone name this browser's Intl does not know falls back to the browser's zone. */
function usableTimeZone(timeZone: string | undefined): string | undefined {
	if (!timeZone) {
		return undefined;
	}
	try {
		new Intl.DateTimeFormat("en-US", { timeZone });
		return timeZone;
	} catch {
		return undefined;
	}
}
