// A submit whose response is not a page (a 413 from the body limits, a 500, a
// proxy's error page) or that never gets one must toast and enable the button
// again, not leave it disabled with no word. router is mocked in its own file:
// mock.module is process-global.
import { afterEach, beforeEach, describe, expect, mock, test } from "bun:test";
import * as inertiaReact from "@inertiajs/react";
import { render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { renderNode } from "../render/structureRenderer";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import type { StructureNode } from "../structure/types";
import { materialize } from "./materialize";
import { httpFailureMessage } from "./submitForm";

type Outcome = "httpException" | "networkError";
let outcome: Outcome = "httpException";
let failure: { status: number; data: unknown } = { status: 413, data: "<!DOCTYPE html>" };
let modalAllowed: unknown[] = [];

mock.module("@inertiajs/react", () => ({
	...inertiaReact,
	router: {
		post: mock(
			(_path: string, _data: unknown, opts?: Record<string, (x: unknown) => unknown>) => {
				// Inertia shows its error modal unless the callback returns false.
				if (outcome === "httpException") {
					modalAllowed.push(opts?.onHttpException?.(failure));
				} else {
					modalAllowed.push(opts?.onNetworkError?.(new Error("Failed to fetch")));
				}
				opts?.onFinish?.(undefined);
			},
		),
		on: mock(() => () => {}),
		visit: mock(() => {}),
	},
}));

function node(kind: string, options: Record<string, unknown>, name?: string): StructureNode {
	return { kind, options, meta: {}, ...(name ? { name } : {}) } as StructureNode;
}

function page(): StructureNode {
	const raw = node(
		"form",
		{
			children: [
				node("text", { label: "Title" }, "title"),
				node("action", { label: "Save", spec: { type: "submit" } }, "save"),
			],
		},
		"post",
	);
	return materialize(raw, { basePath: "/admin/qa", data: { post: { title: "Hello" } } });
}

const originalToastError = toast.error;
let toastError: ReturnType<typeof mock>;

beforeEach(() => {
	toastError = mock(() => "id");
	(toast as unknown as { error: typeof toastError }).error = toastError;
});

afterEach(() => {
	(toast as unknown as { error: typeof originalToastError }).error = originalToastError;
	outcome = "httpException";
	failure = { status: 413, data: "<!DOCTYPE html>" };
	modalAllowed = [];
});

async function clickSave() {
	const Wrap = wrap(() => new Response("{}"));
	const view = render(<Wrap>{renderNode(page())}</Wrap>);
	await view.findByLabelText("Title");
	const save = view.getByTestId("action-save") as HTMLButtonElement;
	await userEvent.setup().click(save);
	await waitFor(() => expect(toastError).toHaveBeenCalledTimes(1));
	await waitFor(() => expect(save.disabled).toBe(false));
	return toastError.mock.calls[0]?.[0];
}

describe("a submit the server answers with an error page", () => {
	test("a 413 toasts and enables Save again, without Inertia's modal", async () => {
		expect(await clickSave()).toBe("Could not save");
		expect(modalAllowed).toEqual([false]);
	});

	test("a JSON error's message is the toast", async () => {
		failure = { status: 500, data: { message: "The CRM is down." } };
		expect(await clickSave()).toBe("The CRM is down.");
	});

	test("a network failure toasts and enables Save again", async () => {
		outcome = "networkError";
		expect(await clickSave()).toBe("Could not save");
		expect(modalAllowed).toEqual([false]);
	});
});

describe("httpFailureMessage", () => {
	test("reads a JSON string body, ignores HTML and blank messages", () => {
		const of = (data: unknown) =>
			httpFailureMessage({ status: 500, data } as never, "fallback");
		expect(of('{"message":"Too many fields."}')).toBe("Too many fields.");
		expect(of("<html>413</html>")).toBe("fallback");
		expect(of({ message: "  " })).toBe("fallback");
		expect(of({})).toBe("fallback");
	});
});
