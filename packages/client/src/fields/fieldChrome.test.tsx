import { expect, test } from "bun:test";
import { render } from "@testing-library/react";
import { FieldChrome } from "./fieldChrome";

test("a required label keeps its * in the same inline run as the text", () => {
	const { getByTestId } = render(
		<FieldChrome fieldId="f" name="f" label="A long label that wraps on a phone" required>
			<input id="f" />
		</FieldChrome>,
	);
	const run = getByTestId("field-label-text");
	expect(run.textContent).toBe("A long label that wraps on a phone*");
	expect(run.lastElementChild?.textContent).toBe("*");
});
