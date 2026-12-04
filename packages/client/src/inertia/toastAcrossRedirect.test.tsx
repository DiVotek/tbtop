import { describe, expect, it } from "bun:test";
import { act, render, waitFor } from "@testing-library/react";
import { Toaster, toast } from "sonner";

// A notify effect followed by a redirect fires the toast, then the visit
// remounts AdminPage and the Toaster it holds: the new Toaster must still
// show the toast (sonner 2.0.7 dropped it).
describe("a toast fired right before a redirect", () => {
	it("is shown by the Toaster of the page the redirect lands on", async () => {
		const before = render(<Toaster />);
		act(() => {
			toast.success("Duplicated: you are editing the copy");
		});
		before.unmount();

		const after = render(<Toaster />);

		await waitFor(() =>
			expect(after.baseElement.textContent).toContain("Duplicated: you are editing the copy"),
		);
	});
});
