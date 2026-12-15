import { describe, expect, it } from "bun:test";
import { render, waitFor } from "@testing-library/react";
import type { SerializedEditorState } from "lexical";
import { RichtextView } from "./richtextView";

describe("RichtextView", () => {
	it("renders an HTML string value as rich content, not literal markup", async () => {
		const { container } = render(<RichtextView state="<h1>Title</h1><p>Body</p>" />);
		await waitFor(() => {
			expect(container.querySelector("h1")?.textContent).toBe("Title");
		});
		expect(container.textContent).not.toContain("<h1>");
		expect(container.textContent).toContain("Body");
	});

	it("keeps quotes and backslashes intact in legacy plain-string values", async () => {
		const { container } = render(<RichtextView state={'say "hi" \\ bye'} />);
		await waitFor(() => {
			expect(container.textContent).toContain('say "hi" \\ bye');
		});
	});

	it("keeps plain text that merely starts with an angle bracket", async () => {
		const { container } = render(<RichtextView state="<3 <not html> stays" />);
		await waitFor(() => {
			expect(container.textContent).toContain("<3 <not html> stays");
		});
	});

	it("renders tables, dividers and aligned blocks from a stored document", async () => {
		const el = (type: string, children: unknown[], extra = {}) => ({
			type,
			children,
			format: "",
			indent: 0,
			direction: null,
			version: 1,
			...extra,
		});
		const text = (t: string) => ({
			type: "text",
			text: t,
			format: 0,
			detail: 0,
			mode: "normal",
			style: "",
			version: 1,
		});
		const cell = (t: string, headerState: number) =>
			el("tablecell", [el("paragraph", [text(t)])], { headerState });
		const state = {
			root: el("root", [
				el("paragraph", [text("Centered")], { format: "center" }),
				{ type: "horizontalrule", version: 1 },
				el("table", [
					el("tablerow", [cell("Name", 1), cell("Price", 1)]),
					el("tablerow", [cell("Tea", 0), cell("3", 0)]),
				]),
			]),
		};
		const { container } = render(
			<RichtextView state={state as unknown as SerializedEditorState} />,
		);
		await waitFor(() => {
			expect(container.querySelectorAll("td, th")).toHaveLength(4);
		});
		expect(container.querySelectorAll("th")).toHaveLength(2);
		expect(container.querySelector("hr")).not.toBeNull();
		const centered = [...container.querySelectorAll("p")].find(
			(p) => p.textContent === "Centered",
		);
		expect(centered?.style.textAlign).toBe("center");
	});
});
