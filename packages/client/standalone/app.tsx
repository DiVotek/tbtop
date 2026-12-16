import "./app.css";

import { createInertiaApp, type ResolvedComponent } from "@inertiajs/react";
import { createRoot } from "react-dom/client";
import { AdminErrorPage, AdminPage } from "../src/index";

// The prebuilt admin client: the bundle a Go panel serves when its host has no
// client build of its own. It renders the panel's two Inertia components; a
// package (or host) that adds field clients or blocks builds its own entry the
// same way, importing its registrations before createInertiaApp.
const components: Record<string, ResolvedComponent> = {
	"admin/page": AdminPage as ResolvedComponent,
	"admin/error": AdminErrorPage as ResolvedComponent,
};

createInertiaApp({
	serverHead: true,
	resolve: (name) => {
		const component = components[name];
		if (!component) {
			throw new Error(`The admin client has no page component ${name}`);
		}

		return component;
	},
	setup({ el, App, props }) {
		createRoot(el).render(<App {...props} />);
	},
});
