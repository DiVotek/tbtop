import { expect, test } from "bun:test";
import { render } from "@testing-library/react";
import { Calendar } from "./calendar";

// The selected day keeps its primary-foreground text on hover. A dark-mode
// hover override to accent-foreground beat it, and on a theme whose dark
// primary is near-white the selected day went white on white.
test("the selected day has no dark hover text override", () => {
	const day = new Date(2026, 11, 10);
	const { container } = render(<Calendar mode="single" selected={day} defaultMonth={day} />);
	const selected = container.querySelector("[data-selected-single='true']");
	expect(selected).not.toBeNull();
	expect(selected?.className).toContain("data-[selected-single=true]:text-primary-foreground");
	expect(selected?.className).not.toContain("dark:hover:text-accent-foreground");
});
