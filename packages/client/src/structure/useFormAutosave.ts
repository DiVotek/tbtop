import { createContext, useContext, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { useParams } from "../app/pageParams";
import { useClient } from "../data/client";
import { useTranslation } from "../i18n/i18n";
import {
	AutosaveEngine,
	AutosaveNetworkError,
	type AutosaveSpec,
	type AutosaveStatus,
} from "./formAutosave";
import type { FormControllerInternal } from "./formController";

type Bag = Record<string, unknown>;

/** The wire spec bound to its page by materializeForm. */
export interface BoundAutosave extends AutosaveSpec {
	/** The action endpoint, `${basePath}/actions/${action}`. */
	endpoint: string;
	/** The form's own submit serialization (uploads, secrets, locale maps). */
	serialize: (data: Bag) => Bag;
	/** True for a key no field of the form renders. */
	writable: (key: string) => boolean;
}

const AutosaveStatusContext = createContext<AutosaveStatus | null>(null);

export const AutosaveStatusProvider = AutosaveStatusContext.Provider;

/** The nearest form's autosave status; null when that form has no autosave. */
export function useAutosaveStatus(): AutosaveStatus | null {
	return useContext(AutosaveStatusContext);
}

/**
 * Runs the form's autosave (see AutosaveEngine for the rules) and installs its
 * settle/release on the controller, so submit and form actions wait for it
 * and autosave holds while they run. Returns
 * null for a form without autosave.
 */
export function useFormAutosave(
	ctrl: FormControllerInternal,
	autosave: BoundAutosave | undefined,
): AutosaveStatus | null {
	const client = useClient();
	const params = useParams();
	const t = useTranslation();
	const [status, setStatus] = useState<AutosaveStatus>({ state: "idle" });
	const live = useRef({ ctrl, autosave, client, params, t });
	live.current = { ctrl, autosave, client, params, t };
	const engineRef = useRef<AutosaveEngine | null>(null);

	const endpoint = autosave?.endpoint;
	const idleMs = (autosave?.idle ?? 0) * 1000;
	const maxMs = (autosave?.max ?? 0) * 1000;
	const { setAutosave } = ctrl;
	useEffect(() => {
		if (!endpoint) {
			return;
		}
		const engine = new AutosaveEngine({ idleMs, maxMs }, engineDeps(live, setStatus));
		engineRef.current = engine;
		setAutosave({ settle: () => engine.settle(), release: () => engine.release() });
		engine.changed();
		return () => {
			engine.dispose();
			engineRef.current = null;
			setAutosave(null);
		};
	}, [endpoint, idleMs, maxMs, setAutosave]);

	useEffect(() => {
		engineRef.current?.changed();
	}, [ctrl.data, ctrl.isDirty]);

	return endpoint ? status : null;
}

interface Live {
	current: {
		ctrl: FormControllerInternal;
		autosave: BoundAutosave | undefined;
		client: ReturnType<typeof useClient>;
		params: Record<string, string>;
		t: ReturnType<typeof useTranslation>;
	};
}

function engineDeps(live: Live, setStatus: (status: AutosaveStatus) => void) {
	return {
		read: () => ({ data: live.current.ctrl.data, dirty: live.current.ctrl.isDirty }),
		post: (data: Bag) => {
			const { autosave, client, params } = live.current;
			if (!autosave) {
				return Promise.resolve(null);
			}
			const payload = { form: autosave.serialize(data), params };
			// fetch rejects with a TypeError only when the request never got an
			// answer; an HTTP error arrives as the client's {status, message}.
			return client.post(autosave.endpoint, { payload }).catch((err: unknown) => {
				throw err instanceof TypeError ? new AutosaveNetworkError(err.message) : err;
			});
		},
		writable: (key: string) => live.current.autosave?.writable(key) ?? false,
		commit: (saved: Bag, submitted: Bag) => live.current.ctrl.rebase(saved, submitted),
		onStatus: setStatus,
		onStop: (message: string | undefined) => {
			toast.error(message ?? live.current.t("form.autosave.failed"));
		},
	};
}
