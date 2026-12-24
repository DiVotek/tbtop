import { describe, expect, mock, test } from "bun:test";
import { fireEvent, render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clientWrapper } from "../testFixtures";
import { UploadForm, type UploadValue } from "./uploadField";

const SAMPLE: UploadValue = { path: "uploads/a.png", url: "/uploads/a.png" };
const SAMPLE2: UploadValue = { path: "uploads/b.png", url: "/uploads/b.png" };

function uploadResponse(path = "uploads/new.png", url = "/uploads/new.png") {
	return { data: { path, url } };
}

describe("UploadForm multi", () => {
	test("a server refusal shows the server's reason, not [object Object]", async () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container, findByText } = render(
			<Wrap>
				<UploadForm
					name="file"
					value={[]}
					onChange={() => {}}
					options={{
						multiple: true,
						upload: async () => {
							// What the data client throws for a 422: a plain TabletopError.
							throw {
								code: "validation",
								message: "This file type is not allowed.",
								status: 422,
							};
						},
					}}
				/>
			</Wrap>,
		);
		const input = container.querySelector("input[type=file]") as HTMLInputElement;
		await userEvent.upload(input, new File(["x"], "virus.exe"));
		await findByText("This file type is not allowed.");
		expect(container.textContent).not.toContain("[object Object]");
	});

	test("uploads each file and emits preview data via onChange", async () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const captured: (UploadValue | UploadValue[] | string | string[] | null)[] = [];
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={null}
					onChange={(v) => captured.push(v)}
					options={{
						multiple: true,
						upload: async (_ctx, file) =>
							uploadResponse(`uploads/${file.name}`, `/uploads/${file.name}`),
					}}
				/>
			</Wrap>,
		);
		const file1 = new File(["x"], "file1.png", { type: "image/png" });
		const file2 = new File(["y"], "file2.png", { type: "image/png" });
		const input = container.querySelector("input[type=file]") as HTMLInputElement;
		await userEvent.upload(input, [file1, file2]);
		await waitFor(() => expect(captured.length).toBe(2));
		const last = captured.at(-1);
		expect(Array.isArray(last)).toBe(true);
		expect((last as UploadValue[]).length).toBe(2);
		expect(last).toEqual([
			{ path: "uploads/file1.png", url: "/uploads/file1.png" },
			{ path: "uploads/file2.png", url: "/uploads/file2.png" },
		]);
	});

	test("maxFiles hides dropzone when limit is reached", () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={[SAMPLE]}
					onChange={() => {}}
					options={{ multiple: true, maxFiles: 1, upload: async () => uploadResponse() }}
				/>
			</Wrap>,
		);
		const input = container.querySelector("input[type=file]");
		expect(input).toBeNull();
	});

	test("shows dropzone when under maxFiles", () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={[SAMPLE]}
					onChange={() => {}}
					options={{ multiple: true, maxFiles: 3, upload: async () => uploadResponse() }}
				/>
			</Wrap>,
		);
		const input = container.querySelector("input[type=file]");
		expect(input).not.toBeNull();
	});

	test("remove emits preview data without the removed item", async () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const captured: (UploadValue | UploadValue[] | string | string[] | null)[] = [];
		const { getAllByRole } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={[SAMPLE, SAMPLE2]}
					onChange={(v) => captured.push(v)}
					options={{ multiple: true, upload: async () => uploadResponse() }}
				/>
			</Wrap>,
		);
		const removeButtons = getAllByRole("button", { name: /remove/i });
		await userEvent.click(removeButtons[0]!);
		const last = captured.at(-1) as UploadValue[];
		expect(last).toHaveLength(1);
		expect(last[0]).toEqual(SAMPLE2);
	});

	test("disabled cannot remove an item", async () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const captured: (UploadValue | UploadValue[] | string | string[] | null)[] = [];
		const { getAllByRole } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={[SAMPLE, SAMPLE2]}
					onChange={(v) => captured.push(v)}
					disabled
					options={{ multiple: true, upload: async () => uploadResponse() }}
				/>
			</Wrap>,
		);
		const removeButtons = getAllByRole("button", { name: /remove/i }) as HTMLButtonElement[];
		expect(removeButtons.every((b) => b.disabled)).toBe(true);
		await userEvent.click(removeButtons[0]!);
		expect(captured).toHaveLength(0);
	});

	test("disabled cannot initiate a drag via the reorder handle", () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={[SAMPLE, SAMPLE2]}
					onChange={() => {}}
					disabled
					options={{
						multiple: true,
						reorderable: true,
						upload: async () => uploadResponse(),
					}}
				/>
			</Wrap>,
		);
		const handles = Array.from(
			container.querySelectorAll("[data-testid^='upload-drag-handle-']"),
		) as HTMLButtonElement[];
		expect(handles.length).toBe(2);
		expect(handles.every((h) => h.disabled)).toBe(true);
	});

	test("reorderable renders drag handles", () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={[SAMPLE, SAMPLE2]}
					onChange={() => {}}
					options={{
						multiple: true,
						reorderable: true,
						upload: async () => uploadResponse(),
					}}
				/>
			</Wrap>,
		);
		const handles = container.querySelectorAll("[data-testid^='upload-drag-handle-']");
		expect(handles.length).toBe(2);
	});

	test("non-reorderable does not render drag handles", () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={[SAMPLE, SAMPLE2]}
					onChange={() => {}}
					options={{ multiple: true, upload: async () => uploadResponse() }}
				/>
			</Wrap>,
		);
		const handles = container.querySelectorAll("[data-testid^='upload-drag-handle-']");
		expect(handles.length).toBe(0);
	});

	test("multiple attribute is set on the file input", () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={null}
					onChange={() => {}}
					options={{ multiple: true, upload: async () => uploadResponse() }}
				/>
			</Wrap>,
		);
		const input = container.querySelector("input[type=file]") as HTMLInputElement;
		expect(input.multiple).toBe(true);
	});

	test("forwards validation and blur props to the multiple file input", () => {
		const Wrap = clientWrapper(() => new Response("{}"));
		const onBlur = mock(() => {});
		const { container } = render(
			<Wrap>
				<UploadForm
					name="files"
					value={null}
					onChange={() => {}}
					onBlur={onBlur}
					invalid
					describedBy="files-error"
					options={{ multiple: true }}
				/>
			</Wrap>,
		);
		const input = container.querySelector("input[type=file]") as HTMLInputElement;
		expect(input.getAttribute("aria-invalid")).toBe("true");
		expect(input.getAttribute("aria-describedby")).toBe("files-error");
		fireEvent.blur(input);
		expect(onBlur).toHaveBeenCalledTimes(1);
	});
});

describe("UploadCell multi", () => {
	test("array value renders count", () => {
		const { UploadCell } = require("./uploadField");
		const { container } = render(<UploadCell value={[SAMPLE, SAMPLE2]} />);
		expect(container.textContent).toContain("2");
	});

	test("empty array renders nothing", () => {
		const { UploadCell } = require("./uploadField");
		const { container } = render(<UploadCell value={[]} />);
		expect(container.textContent).toBe("");
	});

	test("array of string paths renders count", () => {
		const { UploadCell } = require("./uploadField");
		const { container } = render(<UploadCell value={["uploads/a.png", "uploads/b.png"]} />);
		expect(container.textContent).toContain("2");
	});
});

describe("UploadForm multi with image.crop", () => {
	test("crops files one at a time; a cancelled file is skipped and the next still uploads", async () => {
		const seen: string[] = [];
		const Wrap = clientWrapper(() => new Response("{}"));
		const { container, findByTestId, getByRole } = render(
			<Wrap>
				<UploadForm
					name="gallery"
					value={null}
					onChange={() => {}}
					options={{
						multiple: true,
						image: { crop: { aspects: ["1:1"] } },
						upload: async (_ctx, file) => {
							seen.push(file.name);
							return uploadResponse(`uploads/${file.name}`, `/uploads/${file.name}`);
						},
					}}
				/>
			</Wrap>,
		);
		const input = container.querySelector("input[type=file]") as HTMLInputElement;
		await userEvent.upload(input, [
			new File(["x"], "a.jpg", { type: "image/jpeg" }),
			new File(["x"], "b.pdf", { type: "application/pdf" }),
		]);

		await findByTestId("upload-crop-dialog");
		expect(seen).toEqual([]);
		fireEvent.click(getByRole("button", { name: "Cancel" }));

		await waitFor(() => expect(seen).toEqual(["b.pdf"]));
	});
});
