import { describe, expect, test } from "bun:test";
import { Column, FormActions, Radio, S, ViewAction } from "../src";
import { runWithContext } from "../src/dsl/context";
import { BUNDLED_MESSAGES } from "../src/i18n";

const wire = (node: unknown) => JSON.parse(JSON.stringify(node));

/** The labels the DSL writes itself, built in the request's locale (DslDefaultTextsLocaleTest.php). */
function defaultTexts() {
	const s = new S();
	const view = wire(ViewAction.make(s, { loadUsing: () => ({}), render: () => s.stack([]) }));
	const footer = wire(FormActions.saveCancel(s, "/admin/posts"));
	const close = view.options.spec.body.options.children[1].options.children[0];
	return {
		view: view.options.label,
		viewTitle: view.options.spec.title,
		close: close.options.label,
		save: footer.options.children[0].options.label,
		cancel: footer.options.children[1].options.label,
		ternary: wire(new Radio("published").ternary()).options.options.map(
			(o: { label: string }) => o.label,
		),
		copied: wire(Column.make("code").copyable()).copyable.message,
	};
}

describe("DSL default texts", () => {
	test("are English by default", () => {
		expect(defaultTexts()).toEqual({
			view: "View",
			viewTitle: "View record",
			close: "Close",
			save: "Save",
			cancel: "Cancel",
			ternary: ["Any", "Yes", "No"],
			copied: "Copied",
		});
	});

	test("follow the request's locale", () => {
		const texts = runWithContext({ locale: "uk", messages: BUNDLED_MESSAGES.uk }, defaultTexts);
		expect(texts).toEqual({
			view: "Переглянути",
			viewTitle: "Перегляд запису",
			close: "Закрити",
			save: "Зберегти",
			cancel: "Скасувати",
			ternary: ["Будь-яке", "Так", "Ні"],
			copied: "Скопійовано",
		});
	});
});
